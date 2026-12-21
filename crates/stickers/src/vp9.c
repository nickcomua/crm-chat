/* A small C interface over libvpx, so Rust needs none of its structs: one
   VP9 stream in or out, 8-bit 4:2:0. A sticker's transparency is a second
   stream of its own (src/vp9.rs). */

#include <stdlib.h>
#include <string.h>

#include <vpx/vp8cx.h>
#include <vpx/vp8dx.h>
#include <vpx/vpx_decoder.h>
#include <vpx/vpx_encoder.h>

struct crm_vp9_encoder {
  vpx_codec_ctx_t codec;
  vpx_image_t image;
  vpx_codec_iter_t iter;
};

/* Times are in milliseconds. NULL when libvpx refuses the settings. */
struct crm_vp9_encoder *crm_vp9_encoder_new(unsigned width, unsigned height,
                                            unsigned kbps) {
  struct crm_vp9_encoder *self = calloc(1, sizeof *self);
  vpx_codec_enc_cfg_t cfg;
  if (self == NULL) return NULL;
  if (vpx_codec_enc_config_default(vpx_codec_vp9_cx(), &cfg, 0) !=
      VPX_CODEC_OK) {
    free(self);
    return NULL;
  }
  cfg.g_w = width;
  cfg.g_h = height;
  cfg.g_timebase.num = 1;
  cfg.g_timebase.den = 1000;
  cfg.g_threads = 1;
  cfg.g_lag_in_frames = 12;
  cfg.rc_end_usage = VPX_VBR;
  cfg.rc_target_bitrate = kbps;
  cfg.rc_max_quantizer = 60;
  cfg.kf_max_dist = 9999;
  if (vpx_codec_enc_init(&self->codec, vpx_codec_vp9_cx(), &cfg, 0) !=
      VPX_CODEC_OK) {
    free(self);
    return NULL;
  }
  vpx_codec_control(&self->codec, VP8E_SET_CPUUSED, 4);
  /* No hidden frames: each block of the file then has its own transparency
     (the alpha stream's block for the same frame). */
  vpx_codec_control(&self->codec, VP8E_SET_ENABLEAUTOALTREF, 0);
  if (vpx_img_alloc(&self->image, VPX_IMG_FMT_I420, width, height, 16) ==
      NULL) {
    vpx_codec_destroy(&self->codec);
    free(self);
    return NULL;
  }
  self->image.cs = VPX_CS_BT_601;
  self->image.range = VPX_CR_STUDIO_RANGE;
  return self;
}

static void copy_in(unsigned char *to, int to_stride, const unsigned char *from,
                    unsigned width, unsigned height) {
  for (unsigned row = 0; row < height; row++)
    memcpy(to + (size_t)row * to_stride, from + (size_t)row * width, width);
}

/* Encodes one I420 frame (tightly packed planes); NULL planes end the
   stream. 0 when it went well; then crm_vp9_encoder_next has the packets. */
int crm_vp9_encoder_add(struct crm_vp9_encoder *self, const unsigned char *y,
                        const unsigned char *u, const unsigned char *v,
                        long long at, unsigned long lasts) {
  self->iter = NULL;
  if (y == NULL)
    return vpx_codec_encode(&self->codec, NULL, -1, 1, 0, VPX_DL_GOOD_QUALITY);
  unsigned width = self->image.d_w, height = self->image.d_h;
  unsigned half_w = (width + 1) / 2, half_h = (height + 1) / 2;
  copy_in(self->image.planes[0], self->image.stride[0], y, width, height);
  copy_in(self->image.planes[1], self->image.stride[1], u, half_w, half_h);
  copy_in(self->image.planes[2], self->image.stride[2], v, half_w, half_h);
  return vpx_codec_encode(&self->codec, &self->image, at, lasts, 0,
                          VPX_DL_GOOD_QUALITY);
}

/* The next packet: its bytes (valid until the next call), or NULL. */
const unsigned char *crm_vp9_encoder_next(struct crm_vp9_encoder *self,
                                          size_t *length, long long *at,
                                          int *key) {
  const vpx_codec_cx_pkt_t *packet;
  while ((packet = vpx_codec_get_cx_data(&self->codec, &self->iter)) != NULL) {
    if (packet->kind != VPX_CODEC_CX_FRAME_PKT) continue;
    *length = packet->data.frame.sz;
    *at = packet->data.frame.pts;
    *key = (packet->data.frame.flags & VPX_FRAME_IS_KEY) != 0;
    return packet->data.frame.buf;
  }
  return NULL;
}

void crm_vp9_encoder_free(struct crm_vp9_encoder *self) {
  if (self == NULL) return;
  vpx_img_free(&self->image);
  vpx_codec_destroy(&self->codec);
  free(self);
}

struct crm_vp9_decoder {
  vpx_codec_ctx_t codec;
  const vpx_image_t *image;
};

struct crm_vp9_decoder *crm_vp9_decoder_new(void) {
  struct crm_vp9_decoder *self = calloc(1, sizeof *self);
  if (self == NULL) return NULL;
  if (vpx_codec_dec_init(&self->codec, vpx_codec_vp9_dx(), NULL, 0) !=
      VPX_CODEC_OK) {
    free(self);
    return NULL;
  }
  return self;
}

/* The size a packet's frame says it has, before anything is allocated for
   it: 0 when it is a key frame with one. */
int crm_vp9_peek(const unsigned char *data, unsigned length, unsigned *width,
                 unsigned *height) {
  vpx_codec_stream_info_t info;
  memset(&info, 0, sizeof info);
  info.sz = sizeof info;
  if (vpx_codec_peek_stream_info(vpx_codec_vp9_dx(), data, length, &info) !=
      VPX_CODEC_OK)
    return 1;
  *width = info.w;
  *height = info.h;
  return info.is_kf && info.w != 0 && info.h != 0 ? 0 : 1;
}

/* Decodes one packet; 0 when it gave an 8-bit 4:2:0 picture. */
int crm_vp9_decoder_read(struct crm_vp9_decoder *self,
                         const unsigned char *data, unsigned length,
                         unsigned *width, unsigned *height, int *bt709,
                         int *full_range) {
  vpx_codec_iter_t iter = NULL;
  const vpx_image_t *image, *last = NULL;
  self->image = NULL;
  if (vpx_codec_decode(&self->codec, data, length, NULL, 0) != VPX_CODEC_OK)
    return 1;
  while ((image = vpx_codec_get_frame(&self->codec, &iter)) != NULL)
    last = image;
  if (last == NULL || last->fmt != VPX_IMG_FMT_I420) return 2;
  self->image = last;
  *width = last->d_w;
  *height = last->d_h;
  *bt709 = last->cs == VPX_CS_BT_709;
  *full_range = last->range == VPX_CR_FULL_RANGE;
  return 0;
}

/* One plane of the picture just decoded. */
const unsigned char *crm_vp9_decoder_plane(const struct crm_vp9_decoder *self,
                                           int plane, int *stride) {
  if (self->image == NULL || plane < 0 || plane > 2) return NULL;
  *stride = self->image->stride[plane];
  return self->image->planes[plane];
}

void crm_vp9_decoder_free(struct crm_vp9_decoder *self) {
  if (self == NULL) return;
  vpx_codec_destroy(&self->codec);
  free(self);
}

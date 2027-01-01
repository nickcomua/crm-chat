//! Joins single-track fragmented MP4 files (a video-only and an audio-only
//! stream, as YouTube and Instagram serve them for DASH) into one
//! fragmented MP4 with both tracks, without ffmpeg.
//!
//! It works on boxes, not samples: the output's `moov` holds every input's
//! `trak` and `trex` (track ids renumbered 1, 2, …) plus an `mehd` with the
//! whole duration, and the inputs' `moof`+`mdat` pairs follow, interleaved
//! by decode time, with `mfhd` sequence numbers and `tfhd` track ids
//! rewritten. Sample data is copied byte for byte. Each `moof` is copied
//! whole and its `mdat` follows it directly, so `trun` data offsets, which
//! count from the `moof` (`default-base-is-moof`), stay right; an explicit
//! `tfhd` base data offset is moved by the same distance. Index boxes
//! (`sidx`) are dropped because their offsets would be wrong.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::error::{Error, Result};

fn err(message: impl Into<String>) -> Error {
    Error::Mux(message.into())
}

fn u32_at(data: &[u8], at: usize) -> Result<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| err("box too short"))
}

fn u64_at(data: &[u8], at: usize) -> Result<u64> {
    data.get(at..at + 8)
        .map(|b| u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
        .ok_or_else(|| err("box too short"))
}

fn put_u32(data: &mut [u8], at: usize, value: u32) -> Result<()> {
    data.get_mut(at..at + 4)
        .ok_or_else(|| err("box too short"))?
        .copy_from_slice(&value.to_be_bytes());
    Ok(())
}

fn put_u64(data: &mut [u8], at: usize, value: u64) -> Result<()> {
    data.get_mut(at..at + 8)
        .ok_or_else(|| err("box too short"))?
        .copy_from_slice(&value.to_be_bytes());
    Ok(())
}

/// A box inside a byte slice: its type and where its body starts and ends.
#[derive(Clone, Copy)]
struct Child {
    kind: [u8; 4],
    start: usize,
    body: usize,
    end: usize,
}

fn children(data: &[u8], from: usize, to: usize) -> Result<Vec<Child>> {
    let mut out = Vec::new();
    let mut pos = from;
    while pos + 8 <= to {
        let size32 = u32_at(data, pos)?;
        let kind = [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]];
        let (size, header) = match size32 {
            0 => (to - pos, 8),
            1 => (
                usize::try_from(u64_at(data, pos + 8)?).map_err(|_| err("box too large"))?,
                16,
            ),
            n => (n as usize, 8),
        };
        if size < header || pos + size > to {
            return Err(err(format!(
                "box {} overruns its parent",
                String::from_utf8_lossy(&kind)
            )));
        }
        out.push(Child {
            kind,
            start: pos,
            body: pos + header,
            end: pos + size,
        });
        pos += size;
    }
    Ok(out)
}

fn find(list: &[Child], kind: &[u8; 4]) -> Option<Child> {
    list.iter().copied().find(|c| &c.kind == kind)
}

fn need(list: &[Child], kind: &[u8; 4], parent: &str) -> Result<Child> {
    find(list, kind)
        .ok_or_else(|| err(format!("{parent} has no {}", String::from_utf8_lossy(kind))))
}

fn make_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

/// A top-level box of a file.
struct TopBox {
    kind: [u8; 4],
    start: u64,
    size: u64,
}

fn top_level(file: &mut File) -> Result<Vec<TopBox>> {
    let len = file.metadata()?.len();
    let mut out = Vec::new();
    let mut pos = 0u64;
    while pos + 8 <= len {
        file.seek(SeekFrom::Start(pos))?;
        let mut header = [0u8; 8];
        file.read_exact(&mut header)?;
        let size32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        let kind = [header[4], header[5], header[6], header[7]];
        let size = match size32 {
            0 => len - pos,
            1 => {
                let mut large = [0u8; 8];
                file.read_exact(&mut large)?;
                u64::from_be_bytes(large)
            }
            n => u64::from(n),
        };
        if size < 8 || pos + size > len {
            return Err(err(format!(
                "top-level box {} is truncated",
                String::from_utf8_lossy(&kind)
            )));
        }
        out.push(TopBox {
            kind,
            start: pos,
            size,
        });
        pos += size;
    }
    Ok(out)
}

fn read_range(file: &mut File, start: u64, size: u64) -> Result<Vec<u8>> {
    let size = usize::try_from(size).map_err(|_| err("box too large"))?;
    let mut data = vec![0u8; size];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut data)?;
    Ok(data)
}

/// One input file's single track.
struct Track {
    /// The whole `trak` box.
    trak: Vec<u8>,
    /// The whole `trex` box, if the input had one.
    trex: Option<Vec<u8>>,
    track_id: u32,
    timescale: u32,
    default_duration: u32,
}

/// A `moof` and the `mdat` right after it.
struct Fragment {
    input: usize,
    moof: Vec<u8>,
    moof_start: u64,
    mdat_start: u64,
    mdat_size: u64,
    /// Offset of the `mfhd` sequence number inside `moof`.
    sequence_at: usize,
    /// Offset of the `tfhd` track id inside `moof`.
    track_id_at: usize,
    /// Offset of the `tfhd` base data offset inside `moof`, when present.
    base_offset_at: Option<usize>,
    /// Decode time of the first sample and of the end, in track timescale.
    start: u64,
    end: u64,
}

struct Input {
    file: File,
    mvhd: Vec<u8>,
    track: Track,
}

fn parse_track(moov: &[u8]) -> Result<(Vec<u8>, Track)> {
    let boxes = children(moov, 8, moov.len())?;
    let mvhd = need(&boxes, b"mvhd", "moov")?;
    let traks: Vec<Child> = boxes
        .iter()
        .copied()
        .filter(|c| &c.kind == b"trak")
        .collect();
    if traks.len() != 1 {
        return Err(err(format!(
            "expected one track per input, found {}",
            traks.len()
        )));
    }
    let trak = traks[0];
    let trak_children = children(moov, trak.body, trak.end)?;
    let tkhd = need(&trak_children, b"tkhd", "trak")?;
    let version = moov[tkhd.body];
    let track_id = u32_at(moov, tkhd.body + if version == 1 { 20 } else { 12 })?;
    let mdia = need(&trak_children, b"mdia", "trak")?;
    let mdhd = need(&children(moov, mdia.body, mdia.end)?, b"mdhd", "mdia")?;
    let timescale = u32_at(moov, mdhd.body + if moov[mdhd.body] == 1 { 20 } else { 12 })?;
    let mut trex = None;
    let mut default_duration = 0;
    if let Some(mvex) = find(&boxes, b"mvex") {
        for child in children(moov, mvex.body, mvex.end)? {
            if &child.kind == b"trex" && u32_at(moov, child.body + 4)? == track_id {
                default_duration = u32_at(moov, child.body + 12)?;
                trex = Some(moov[child.start..child.end].to_vec());
            }
        }
    }
    Ok((
        moov[mvhd.start..mvhd.end].to_vec(),
        Track {
            trak: moov[trak.start..trak.end].to_vec(),
            trex,
            track_id,
            timescale,
            default_duration,
        },
    ))
}

fn parse_fragment(
    input: usize,
    track: &Track,
    moof: Vec<u8>,
    moof_start: u64,
    mdat: &TopBox,
    running_start: u64,
) -> Result<Fragment> {
    let boxes = children(&moof, 8, moof.len())?;
    let mfhd = need(&boxes, b"mfhd", "moof")?;
    let trafs: Vec<Child> = boxes
        .iter()
        .copied()
        .filter(|c| &c.kind == b"traf")
        .collect();
    if trafs.len() != 1 {
        return Err(err(format!(
            "expected one traf per moof, found {}",
            trafs.len()
        )));
    }
    let traf = children(&moof, trafs[0].body, trafs[0].end)?;
    let tfhd = need(&traf, b"tfhd", "traf")?;
    let flags = u32_at(&moof, tfhd.body)? & 0x00FF_FFFF;
    if u32_at(&moof, tfhd.body + 4)? != track.track_id {
        return Err(err("a fragment belongs to another track"));
    }
    let mut at = tfhd.body + 8;
    let base_offset_at = (flags & 0x01 != 0).then_some(at);
    if flags & 0x01 != 0 {
        at += 8;
    }
    if flags & 0x02 != 0 {
        at += 4;
    }
    let default_duration = if flags & 0x08 != 0 {
        u32_at(&moof, at)?
    } else {
        track.default_duration
    };
    let start = match find(&traf, b"tfdt") {
        Some(tfdt) if moof[tfdt.body] == 1 => u64_at(&moof, tfdt.body + 4)?,
        Some(tfdt) => u64::from(u32_at(&moof, tfdt.body + 4)?),
        None => running_start,
    };
    let mut duration = 0u64;
    for trun in traf.iter().filter(|c| &c.kind == b"trun") {
        let flags = u32_at(&moof, trun.body)? & 0x00FF_FFFF;
        let count = u32_at(&moof, trun.body + 4)?;
        let mut at = trun.body + 8;
        if flags & 0x001 != 0 {
            at += 4;
        }
        if flags & 0x004 != 0 {
            at += 4;
        }
        if flags & 0x100 == 0 {
            duration += u64::from(count) * u64::from(default_duration);
            continue;
        }
        let per_sample = 4 * [0x100, 0x200, 0x400, 0x800]
            .iter()
            .filter(|bit| flags & **bit != 0)
            .count();
        for _ in 0..count {
            duration += u64::from(u32_at(&moof, at)?);
            at += per_sample;
        }
    }
    Ok(Fragment {
        input,
        sequence_at: mfhd.body + 4,
        track_id_at: tfhd.body + 4,
        base_offset_at,
        moof,
        moof_start,
        mdat_start: mdat.start,
        mdat_size: mdat.size,
        start,
        end: start + duration,
    })
}

fn open_input(index: usize, path: &Path) -> Result<(Input, Vec<Fragment>)> {
    let mut file = File::open(path)?;
    let boxes = top_level(&mut file)?;
    let moov = boxes
        .iter()
        .find(|b| &b.kind == b"moov")
        .ok_or_else(|| err(format!("{} has no moov", path.display())))?;
    let moov = read_range(&mut file, moov.start, moov.size)?;
    let (mvhd, track) = parse_track(&moov)?;
    let mut fragments = Vec::new();
    let mut running = 0u64;
    for (i, top) in boxes.iter().enumerate() {
        if &top.kind != b"moof" {
            continue;
        }
        let mdat = boxes
            .get(i + 1)
            .filter(|b| &b.kind == b"mdat")
            .ok_or_else(|| err("a moof is not followed by its mdat"))?;
        let moof = read_range(&mut file, top.start, top.size)?;
        let fragment = parse_fragment(index, &track, moof, top.start, mdat, running)?;
        running = fragment.end;
        fragments.push(fragment);
    }
    if fragments.is_empty() {
        return Err(err(format!("{} is not a fragmented MP4", path.display())));
    }
    Ok((Input { file, mvhd, track }, fragments))
}

fn ftyp() -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(b"isom");
    body.extend_from_slice(&0x200u32.to_be_bytes());
    for brand in [b"isom", b"iso6", b"iso2", b"avc1", b"mp41"] {
        body.extend_from_slice(brand);
    }
    make_box(b"ftyp", &body)
}

fn moov(inputs: &[Input], fragments: &[Fragment]) -> Result<Vec<u8>> {
    let mut mvhd = inputs[0].mvhd.clone();
    let mvhd_body = 8;
    let version = mvhd[mvhd_body];
    let timescale = u32_at(&mvhd, mvhd_body + if version == 1 { 20 } else { 12 })?;
    let total = inputs
        .iter()
        .enumerate()
        .map(|(i, input)| {
            let end = fragments
                .iter()
                .filter(|f| f.input == i)
                .map(|f| f.end)
                .max()
                .unwrap_or(0);
            (u128::from(end) * u128::from(timescale) / u128::from(input.track.timescale.max(1)))
                as u64
        })
        .max()
        .unwrap_or(0);
    if version == 1 {
        put_u64(&mut mvhd, mvhd_body + 24, total)?;
    } else {
        put_u32(
            &mut mvhd,
            mvhd_body + 16,
            u32::try_from(total).unwrap_or(u32::MAX),
        )?;
    }
    let next_track_at = mvhd.len() - 4;
    put_u32(&mut mvhd, next_track_at, inputs.len() as u32 + 1)?;

    let mut body = mvhd;
    let mut mvex = Vec::new();
    let mut mehd = vec![1, 0, 0, 0];
    mehd.extend_from_slice(&total.to_be_bytes());
    mvex.extend(make_box(b"mehd", &mehd));
    for (i, input) in inputs.iter().enumerate() {
        let track_id = i as u32 + 1;
        let mut trak = input.track.trak.clone();
        let trak_children = children(&trak, 8, trak.len())?;
        let tkhd = need(&trak_children, b"tkhd", "trak")?;
        let id_at = tkhd.body + if trak[tkhd.body] == 1 { 20 } else { 12 };
        put_u32(&mut trak, id_at, track_id)?;
        body.extend(trak);
        let mut trex = input.track.trex.clone().unwrap_or_else(|| {
            let mut empty = vec![0u8; 24];
            empty[11] = 1; // default_sample_description_index
            make_box(b"trex", &empty)
        });
        put_u32(&mut trex, 12, track_id)?;
        mvex.extend(trex);
    }
    body.extend(make_box(b"mvex", &mvex));
    Ok(make_box(b"moov", &body))
}

/// Joins `inputs` (single-track fragmented MP4 files, video first) into
/// one fragmented MP4 at `output`.
pub fn merge(inputs: &[&Path], output: &Path) -> Result<()> {
    if inputs.is_empty() {
        return Err(err("nothing to merge"));
    }
    let mut opened = Vec::new();
    let mut fragments = Vec::new();
    for (i, path) in inputs.iter().enumerate() {
        let (input, mut list) = open_input(i, path)?;
        opened.push(input);
        fragments.append(&mut list);
    }
    // Interleave by decode time in seconds; the sort is stable, so on a tie
    // the earlier input (video) comes first.
    fragments.sort_by(|a, b| {
        let at = |f: &Fragment| f.start as f64 / f64::from(opened[f.input].track.timescale.max(1));
        at(a).total_cmp(&at(b))
    });

    let mut out = BufWriter::new(File::create(output)?);
    let head = [ftyp(), moov(&opened, &fragments)?].concat();
    out.write_all(&head)?;
    let mut position = head.len() as u64;
    for (sequence, fragment) in fragments.iter_mut().enumerate() {
        let mut moof = std::mem::take(&mut fragment.moof);
        put_u32(&mut moof, fragment.sequence_at, sequence as u32 + 1)?;
        put_u32(&mut moof, fragment.track_id_at, fragment.input as u32 + 1)?;
        if let Some(at) = fragment.base_offset_at {
            let old = u64_at(&moof, at)?;
            let moved = old
                .checked_sub(fragment.moof_start)
                .ok_or_else(|| err("a base data offset points before its moof"))?;
            put_u64(&mut moof, at, position + moved)?;
        }
        if fragment.mdat_start != fragment.moof_start + moof.len() as u64 {
            return Err(err("a moof is not directly followed by its mdat"));
        }
        out.write_all(&moof)?;
        let file = &mut opened[fragment.input].file;
        file.seek(SeekFrom::Start(fragment.mdat_start))?;
        let copied = io::copy(&mut Read::take(&mut *file, fragment.mdat_size), &mut out)?;
        if copied != fragment.mdat_size {
            return Err(err("an input ended inside an mdat"));
        }
        position += moof.len() as u64 + fragment.mdat_size;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn full_box(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
        let mut data = vec![version];
        data.extend_from_slice(&flags.to_be_bytes()[1..]);
        data.extend_from_slice(body);
        make_box(kind, &data)
    }

    /// A tiny single-track fragmented MP4: `fragments` fragments of
    /// `samples` samples of `duration` ticks each, every sample 3 bytes of
    /// `fill + fragment index`.
    pub(crate) fn fmp4(
        track_id: u32,
        timescale: u32,
        handler: &[u8; 4],
        fragments: u32,
        samples: u32,
        duration: u32,
        fill: u8,
    ) -> Vec<u8> {
        let mut mvhd = vec![0u8; 96];
        mvhd[8..12].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[92..96].copy_from_slice(&(track_id + 1).to_be_bytes());
        let mut tkhd = vec![0u8; 80];
        tkhd[8..12].copy_from_slice(&track_id.to_be_bytes());
        let mut mdhd = vec![0u8; 20];
        mdhd[8..12].copy_from_slice(&timescale.to_be_bytes());
        let mut hdlr = vec![0u8; 4];
        hdlr.extend_from_slice(handler);
        hdlr.extend_from_slice(&[0u8; 13]);
        let mdia = make_box(
            b"mdia",
            &[
                full_box(b"mdhd", 0, 0, &mdhd),
                full_box(b"hdlr", 0, 0, &hdlr),
            ]
            .concat(),
        );
        let trak = make_box(b"trak", &[full_box(b"tkhd", 0, 3, &tkhd), mdia].concat());
        let mut trex = Vec::new();
        for value in [track_id, 1, duration, 0, 0] {
            trex.extend_from_slice(&value.to_be_bytes());
        }
        let mvex = make_box(b"mvex", &full_box(b"trex", 0, 0, &trex));
        let moov = make_box(
            b"moov",
            &[full_box(b"mvhd", 0, 0, &mvhd), trak, mvex].concat(),
        );
        let mut file = [
            make_box(b"ftyp", b"dash\0\0\0\0iso6"),
            moov,
            make_box(b"sidx", &[0u8; 24]),
        ]
        .concat();
        for f in 0..fragments {
            let payload = vec![fill + f as u8; 3 * samples as usize];
            let mut trun = Vec::new();
            trun.extend_from_slice(&samples.to_be_bytes());
            trun.extend_from_slice(&0u32.to_be_bytes()); // data offset, set below
            for _ in 0..samples {
                trun.extend_from_slice(&3u32.to_be_bytes());
            }
            let traf_body = |trun: &[u8]| {
                [
                    full_box(b"tfhd", 0, 0x02_0000, &track_id.to_be_bytes()),
                    full_box(
                        b"tfdt",
                        1,
                        0,
                        &(u64::from(f * samples * duration)).to_be_bytes(),
                    ),
                    full_box(b"trun", 0, 0x201, trun),
                ]
                .concat()
            };
            let mfhd = full_box(b"mfhd", 0, 0, &(f + 1).to_be_bytes());
            let moof_len = make_box(
                b"moof",
                &[mfhd.clone(), make_box(b"traf", &traf_body(&trun))].concat(),
            )
            .len();
            trun[4..8].copy_from_slice(&(moof_len as u32 + 8).to_be_bytes());
            let moof = make_box(
                b"moof",
                &[mfhd, make_box(b"traf", &traf_body(&trun))].concat(),
            );
            file.extend(moof);
            file.extend(make_box(b"mdat", &payload));
        }
        file
    }

    #[test]
    fn merges_video_and_audio_fragments() {
        let dir = std::env::temp_dir().join(format!("linkmedia-mux-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("video.mp4");
        let audio = dir.join("audio.mp4");
        let output = dir.join("out.mp4");
        // Video: 3 fragments of 2 s (15360 Hz); audio: 2 fragments of 3 s (44100 Hz), track id 1 too.
        std::fs::write(&video, fmp4(1, 15360, b"vide", 3, 4, 7680, 10)).unwrap();
        std::fs::write(&audio, fmp4(1, 44100, b"soun", 2, 3, 44100, 100)).unwrap();
        merge(&[&video, &audio], &output).unwrap();
        let data = std::fs::read(&output).unwrap();

        let top = children(&data, 0, data.len()).unwrap();
        let kinds: Vec<&[u8]> = top.iter().map(|c| &c.kind[..]).collect();
        assert_eq!(kinds[..2], [b"ftyp", b"moov"]);
        assert!(!kinds.contains(&&b"sidx"[..]));

        let moov = top[1];
        let moov_children = children(&data, moov.body, moov.end).unwrap();
        let traks: Vec<Child> = moov_children
            .iter()
            .copied()
            .filter(|c| &c.kind == b"trak")
            .collect();
        let ids: Vec<u32> = traks
            .iter()
            .map(|t| {
                let tkhd = need(&children(&data, t.body, t.end).unwrap(), b"tkhd", "trak").unwrap();
                u32_at(&data, tkhd.body + 12).unwrap()
            })
            .collect();
        assert_eq!(ids, [1, 2]);
        let mvex = need(&moov_children, b"mvex", "moov").unwrap();
        let mvex_children = children(&data, mvex.body, mvex.end).unwrap();
        let mehd = need(&mvex_children, b"mehd", "mvex").unwrap();
        assert_eq!(
            u64_at(&data, mehd.body + 4).unwrap(),
            6000,
            "6 s at the 1000 Hz movie timescale"
        );
        let trex_ids: Vec<u32> = mvex_children
            .iter()
            .filter(|c| &c.kind == b"trex")
            .map(|c| u32_at(&data, c.body + 4).unwrap())
            .collect();
        assert_eq!(trex_ids, [1, 2]);

        // Fragments: by time v0(0s) a0(0s) v1(2s) a1(3s) v2(4s); sequence 1..; data offsets still hit the payloads.
        let mut order = Vec::new();
        let mut sequence = Vec::new();
        for (i, moof) in top.iter().enumerate().filter(|(_, c)| &c.kind == b"moof") {
            let parts = children(&data, moof.body, moof.end).unwrap();
            sequence.push(u32_at(&data, need(&parts, b"mfhd", "moof").unwrap().body + 4).unwrap());
            let traf = need(&parts, b"traf", "moof").unwrap();
            let traf_parts = children(&data, traf.body, traf.end).unwrap();
            let track =
                u32_at(&data, need(&traf_parts, b"tfhd", "traf").unwrap().body + 4).unwrap();
            let trun = need(&traf_parts, b"trun", "traf").unwrap();
            let offset = u32_at(&data, trun.body + 8).unwrap() as usize;
            let first = data[moof.start + offset];
            assert_eq!(top[i + 1].kind, *b"mdat");
            order.push((track, first));
        }
        assert_eq!(order, [(1, 10), (2, 100), (1, 11), (2, 101), (1, 12)]);
        assert_eq!(sequence, [1, 2, 3, 4, 5]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_a_progressive_mp4() {
        let dir = std::env::temp_dir().join(format!("linkmedia-mux-flat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut file = fmp4(1, 1000, b"vide", 1, 1, 1000, 0);
        // Cut the fragments off: only ftyp, moov and sidx stay.
        let top = children(&file, 0, file.len()).unwrap();
        file.truncate(top[3].start);
        let path = dir.join("flat.mp4");
        std::fs::write(&path, file).unwrap();
        assert!(merge(&[&path], &dir.join("out.mp4")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

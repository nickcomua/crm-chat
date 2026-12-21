/**
 * A map in an element: MapLibre drawing OpenFreeMap's tiles (OpenStreetMap
 * data; no key, no account). It loads only when a map opens, so nobody is
 * contacted before that (docs/plans/network-access.md): a card in the
 * thread is drawn without one.
 *
 * With `pick`, a pin stands in the middle and the map moves under it, as in
 * Telegram's and WhatsApp's apps; what the person moves it to is reported.
 * Without, a marker stands at the point and the map follows it.
 */
import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'
import type { Map as Maplibre, Marker } from 'maplibre-gl'

const STYLE = 'https://tiles.openfreemap.org/styles/liberty'

export type MapEvent =
  | {
      readonly kind: 'moved'
      readonly latitude: number
      readonly longitude: number
    }
  // No map here: no WebGL, or the tiles cannot be reached.
  | { readonly kind: 'failed' }

const loadMaplibre = async () => {
  const [maplibre, { default: worker }] = await Promise.all([
    import('maplibre-gl'),
    // Its worker as a file of the page's own: the page's policy allows no
    // script from a blob in the apps.
    import('maplibre-gl/dist/maplibre-gl-worker.mjs?url'),
    import('maplibre-gl/dist/maplibre-gl.css'),
  ])
  maplibre.setWorkerUrl(worker)
  return maplibre
}

export const ShowMap = Mount.makeStream(
  'ShowMap',
  {
    args: {
      latitude: Schema.Number,
      longitude: Schema.Number,
      zoom: Schema.Number,
      pick: Schema.Boolean,
      // Goes to the point again when it changes, though the point is the same.
      flights: Schema.Number,
    },
  },
  (node: HTMLElement, first, changes) =>
    Stream.callback<MapEvent>(
      Effect.fnUntraced(function* (queue) {
        let args = first
        let stopped = false
        let map: Maplibre | undefined
        let marker: Marker | undefined
        const failed = () => {
          if (!stopped) {
            Queue.offerUnsafe(queue, { kind: 'failed' })
          }
        }
        const start = async () => {
          const maplibre = await loadMaplibre()
          if (stopped) {
            return
          }
          const shown = new maplibre.Map({
            container: node,
            style: STYLE,
            center: [args.longitude, args.latitude],
            zoom: args.zoom,
            attributionControl: { compact: true },
            pitchWithRotate: false,
            dragRotate: false,
          })
          map = shown
          shown.touchZoomRotate.disableRotation()
          // One tile that fails is no reason to give the map up.
          shown.on('error', () => {
            if (!shown.isStyleLoaded()) {
              failed()
            }
          })
          shown.on('load', () => {
            node.dataset['map'] = 'ready'
          })
          if (args.pick) {
            shown.on('moveend', () => {
              const { lat, lng } = shown.getCenter().wrap()
              Queue.offerUnsafe(queue, {
                kind: 'moved',
                latitude: lat,
                longitude: lng,
              })
            })
          } else {
            marker = new maplibre.Marker({ color: '#3390ec' })
              .setLngLat([args.longitude, args.latitude])
              .addTo(shown)
          }
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            start().catch(failed)
          }),
          () =>
            Effect.sync(() => {
              stopped = true
              map?.remove()
              delete node.dataset['map']
            }),
        )
        yield* Stream.runForEach(changes, next =>
          Effect.sync(() => {
            const moved =
              next.latitude !== args.latitude ||
              next.longitude !== args.longitude ||
              next.flights !== args.flights
            args = next
            if (!moved) {
              return
            }
            const center: [number, number] = [next.longitude, next.latitude]
            marker?.setLngLat(center)
            map?.easeTo({
              center,
              ...(next.pick
                ? { zoom: Math.max(map.getZoom(), next.zoom) }
                : {}),
            })
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)

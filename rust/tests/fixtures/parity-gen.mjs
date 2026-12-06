// Writes the TypeScript library's output for the Rust parity tests (rust/tests/parity.rs).
//
//   npx tsc -p tsconfig.json --outDir /tmp/zdist
//   DIST=/tmp/zdist MODE=small node rust/tests/fixtures/parity-gen.mjs        # the committed reference.json
//   DIST=/tmp/zdist MODE=month SHARD=0..11 OUT=ref.json node ...              # every place, 2 days of a month
//   DIST=/tmp/zdist MODE=grid SHARD=0..3 OUT=ref.json node ...                # worldwide coordinate grid
//   DIST=/tmp/zdist MODE=misc OUT=ref.json node ...                           # search, geo, communities, all ids
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath, pathToFileURL } from 'node:url'

const Z = await import(pathToFileURL(`${process.env.DIST}/index.js`).href)
const assets = fileURLToPath(new URL('../../../assets/', import.meta.url))
Z.configure({ loader: async (f) => { const b = readFileSync(assets + f); return b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength) } })
const MODE = process.env.MODE ?? 'small'
const SHARD = Number(process.env.SHARD ?? 0)
const OUT = process.env.OUT ?? fileURLToPath(new URL('reference.json', import.meta.url))
const count = await Z.placeCount()

const ms = (inst) => Object.fromEntries(Object.entries(inst).map(([k, v]) => [k, v == null ? null : Z.epochMs(v)]))
function run(place, date, withSpecial) {
  const c = { date, instants: ms(Z.zmanInstants(place, date)), strings: Z.computeZmanim(place, date) }
  if (withSpecial) {
    c.special = {}
    for (const kind of Object.keys(Z.SPECIAL_KINDS)) Object.assign(c.special, Z.specialZmanim(place, date, kind))
  }
  return c
}
async function listed(ids, dates) {
  const atmospheres = await Z.getAtmospheres()
  const out = []
  for (const id of ids) {
    const p = { ...(await Z.getPlace(id)), terrainHorizon: await Z.getTerrainHorizon(id), atmospheres }
    for (const date of dates) out.push({ id, ...run(p, date, true) })
  }
  return out
}
function grid(lats, lngs, dates) {
  const out = []
  let k = 0
  for (const lat of lats) for (const lng of lngs) {
    k++
    const temps = Array.from({ length: 12 }, (_, m) => Math.round(25 - Math.abs(lat) * 0.5 + (lat >= 0 ? -1 : 1) * 8 * Math.cos(2 * Math.PI * m / 12)))
    const place = {
      lat, lng, tzid: 'UTC', elevation: [0, 35, 400, 1800][k % 4],
      monthlyTemperatureC: k % 3 === 0 ? 'standard' : temps,
      ...(k % 2 ? { rawOffsetMinutes: Math.round(lng / 15) * 60 } : {}),
      ...(k % 3 === 1 ? { monthlySunriseTemperatureC: temps.map((t) => t - 4), monthlySunsetTemperatureC: temps.map((t) => t + 3) } : {}),
      ...(k % 5 === 2 ? { monthlyMinTemperatureC: temps.map((t) => t - 6), monthlyMaxTemperatureC: temps.map((t) => t + 6) } : {}),
    }
    const withAtm = k % 4 !== 3
    for (const date of dates) {
      const p = withAtm ? { ...place, atmospheres: globalThis.atm } : place
      out.push({ place: { ...place, atmospheres: withAtm }, ...run(p, date, true) })
    }
  }
  return out
}
const range = (a, b, s) => Array.from({ length: Math.floor((b - a) / s) + 1 }, (_, i) => a + i * s)
const allIds = range(1, count, 1)

let ref = { tzdata: process.versions.tz }
if (MODE === 'small') {
  globalThis.atm = await Z.getAtmospheres()
  const ids = [1, 2, 3, 42, 100, ...range(7, count, 150)]
  const dates = [[2026, 1, 1], [2026, 3, 20], [2026, 6, 21], [2026, 9, 23], [2026, 12, 6], [2025, 2, 14], [2030, 7, 31]].map(([year, month, day]) => ({ year, month, day }))
  ref.cases = await listed(ids, dates)
  ref.bareCases = grid([-36.85, 21.3, 40.71, 69.65], [-157.85, 18.95, 174.76], dates.slice(0, 3))
  ref.misc = await misc(ids, ['ירוש', 'new', 'tel', 'a', ''])
} else if (MODE === 'month') {
  const year = 2024 + SHARD
  ref.cases = await listed(allIds, [1, 16].map((day) => ({ year, month: SHARD + 1, day })))
} else if (MODE === 'grid') {
  globalThis.atm = await Z.getAtmospheres()
  const years = [1995, 2003, 2020, 2027, 2049, 2075, 2100, 2160]
  const dates = range(1, 12, 1).map((month) => ({ year: years[(month + SHARD) % years.length], month, day: 1 + ((month * 7 + SHARD * 5) % 28) }))
  const lats = range(-78 + SHARD, 78, 4).map((v) => v + 0.37)
  ref.bareCases = grid(lats, range(-180, 150, 30).map((v) => v + 1.3 * SHARD + 0.11), dates)
} else if (MODE === 'misc') {
  const names = await Z.listPlaces('en')
  const queries = ['ירוש', 'בני', 'new', 'tel', 'san', 'a', 'é', 'z', '', ...names.slice(1).filter((_, i) => i % 40 === 0).map((n) => n.slice(0, 4))]
  ref.misc = await misc(allIds, queries)
}
async function misc(ids, queries) {
  const search = []
  for (const q of queries) for (const lang of ['he', 'en']) search.push({ q, lang, limit: 50, hits: await Z.searchPlaces(q, lang) })
  const nearest = []
  for (let lat = -60; lat <= 70; lat += 7.3) for (let lng = -170; lng <= 170; lng += 11.1) nearest.push({ lat, lng, id: await Z.nearestPlaceId(lat, lng) })
  const geo = await Z.listPlaceGeo()
  const communities = await Z.listCommunities('en')
  const primary = {}
  for (const c of [null, ...communities.map((x) => x.id)]) primary[c ?? ''] = await Z.primaryZmanim(c, 1)
  const places = []
  for (const id of ids) {
    const p = await Z.getPlace(id)
    places.push({ id, country: geo.countryOf(id), city: geo.cityOf(id), candles: await Z.defaultCandlesFor(id), community: await Z.defaultCommunityFor(id), lat: p.lat, lng: p.lng, elevation: p.elevation, tzid: p.tzid, raw: p.rawOffsetMinutes })
  }
  const shown = { groups: Object.fromEntries(Z.ZMAN_NAMES.map((n) => [n, Z.opinionGroup(n)])), defaults: Z.DEFAULT_SHOWN, byCommunity: [] }
  for (const c of [undefined, null, ...communities.map((x) => x.id)]) {
    for (const id of ids.filter((_, i) => i % 25 === 0)) shown.byCommunity.push({ community: c === undefined ? '*' : c, id, lines: await Z.defaultShownZmanim(c, id) })
  }
  return { search, nearest, communities: { en: communities, he: await Z.listCommunities('he') }, primary, places, shown }
}
writeFileSync(OUT, JSON.stringify(ref))
console.log(MODE, SHARD, (ref.cases?.length ?? 0) + (ref.bareCases?.length ?? 0), 'cases')

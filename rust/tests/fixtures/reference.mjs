import { readFileSync, writeFileSync } from 'node:fs'
// Usage: npx tsc -p tsconfig.json --outDir /tmp/zdist && node rust/tests/fixtures/reference.mjs /tmp/zdist [out.json] [step]
import { fileURLToPath, pathToFileURL } from 'node:url'
const Z = await import(pathToFileURL(process.argv[2] + '/index.js').href)
const assets = fileURLToPath(new URL('../../../assets/', import.meta.url))
Z.configure({ loader: async (f) => { const b = readFileSync(assets + f); return b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength) } })
const count = await Z.placeCount()
const ids = [1, 2, 3, 42, 100]
const step = Number(process.argv[4] ?? 150)
for (let id = 7; id <= count; id += step) ids.push(id)
const dates = [[2026, 1, 1], [2026, 3, 20], [2026, 6, 21], [2026, 9, 23], [2026, 12, 6], [2025, 2, 14], [2030, 7, 31]]
const cases = []
for (const id of ids) {
  const base = await Z.getPlace(id)
  const p = { ...base, terrainHorizon: await Z.getTerrainHorizon(id), atmospheres: await Z.getAtmospheres() }
  for (const [year, month, day] of dates) {
    const date = { year, month, day }
    const inst = Z.zmanInstants(p, date)
    const instants = {}
    for (const [k, v] of Object.entries(inst)) instants[k] = v == null ? null : Z.epochMs(v)
    const strings = Z.computeZmanim(p, date)
    const special = {}
    for (const kind of Object.keys(Z.SPECIAL_KINDS)) Object.assign(special, Z.specialZmanim(p, date, kind))
    cases.push({ id, date, instants, strings, special })
  }
}
// Bare coordinates: standard temperatures, no atmosphere table; and the US 1976 column.
const bare = [
  { lat: 40.7128, lng: -74.006, tzid: 'America/New_York', elevation: 10, monthlyTemperatureC: 'standard' },
  { lat: 69.6496, lng: 18.956, tzid: 'Europe/Oslo', elevation: 0, monthlyTemperatureC: 'standard' },
  { lat: -36.85, lng: 174.76, tzid: 'Pacific/Auckland', rawOffsetMinutes: 720, elevation: 50, monthlyTemperatureC: [20, 20, 19, 17, 14, 12, 11, 12, 13, 15, 17, 19] },
  { lat: 21.3, lng: -157.85, tzid: 'Pacific/Honolulu', rawOffsetMinutes: -600, elevation: 5, monthlyTemperatureC: 'standard' },
]
const bareCases = []
for (const p of bare) for (const [year, month, day] of dates) {
  const inst = Z.zmanInstants(p, { year, month, day })
  const instants = {}
  for (const [k, v] of Object.entries(inst)) instants[k] = v == null ? null : Z.epochMs(v)
  bareCases.push({ place: p, date: { year, month, day }, instants, strings: Z.computeZmanim(p, { year, month, day }) })
}
const search = { he: await Z.searchPlaces('ירוש', 'he'), en: await Z.searchPlaces('new', 'en', 20), nearest: await Z.nearestPlaceId(32.08, 34.78) }
const communities = { list: await Z.listCommunities('en'), primary: await Z.primaryZmanim('ashkenaz', 1), candles: await Promise.all(ids.slice(0, 30).map((i) => Z.defaultCandlesFor(i))), def: await Promise.all(ids.slice(0, 30).map((i) => Z.defaultCommunityFor(i))) }
const geo = await Z.listPlaceGeo()
const geoRows = ids.map((i) => [i, geo.countryOf(i), geo.cityOf(i)])
writeFileSync(process.argv[3] ?? fileURLToPath(new URL('reference.json', import.meta.url)), JSON.stringify({ cases, bareCases, search, communities, geoRows, ids: ids.slice(0, 30) }))
console.log(cases.length, bareCases.length)

// Generates ../icons.generated.js: one white glyph and one coloured halo per app, as PNG
// data URLs, because Companion image elements only take raster images.
// Glyphs come from Simple Icons (CC0); brands missing there are drawn in ./custom-icons.mjs.
// Run with `yarn icons` after changing the list below. The output is committed.
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { Resvg } from '@resvg/resvg-js'
import * as simpleIcons from 'simple-icons'
import { CUSTOM_GLYPHS } from './custom-icons.mjs'

const GLYPH_SIZE = 72
const HALO_SIZE = 48
const BADGE_SIZE = 64

// key: Simple Icons slug, or a key of CUSTOM_GLYPHS.
// app: the Windows process name used when the preset is placed before the app was ever seen.
// color: overrides the brand colour, needed when that colour is black or too dark for a halo.
const APPS = [
	{ key: 'spotify', title: 'Spotify', app: 'Spotify' },
	{ key: 'applemusic', title: 'Apple Music', app: 'AppleMusic' },
	{ key: 'itunes', title: 'iTunes', app: 'iTunes' },
	{ key: 'deezer', title: 'Deezer', app: 'Deezer' },
	{ key: 'tidal', title: 'TIDAL', app: 'TIDAL', color: '#C8CDD6' },
	{ key: 'youtubemusic', title: 'YouTube Music', app: 'YouTube Music' },
	{ key: 'amazonmusic', title: 'Amazon Music', app: 'Amazon Music', color: '#25D1DA' },
	{ key: 'qobuz', title: 'Qobuz', app: 'Qobuz', color: '#3D7BFF' },
	{ key: 'foobar2000', title: 'foobar2000', app: 'foobar2000', color: '#C8CDD6' },
	{ key: 'musicbee', title: 'MusicBee', app: 'MusicBee', color: '#F5C518' },
	{ key: 'windowsmediaplayer', title: 'Media Player', app: 'Microsoft.Media.Player', color: '#0A84FF' },
	{ key: 'vlcmediaplayer', title: 'VLC', app: 'vlc' },
	{ key: 'mpv', title: 'mpv', app: 'mpv', color: '#B45CB4' },
	{ key: 'plex', title: 'Plex', app: 'Plex' },
	{ key: 'kodi', title: 'Kodi', app: 'kodi' },
	{ key: 'netflix', title: 'Netflix', app: 'Netflix' },
	{ key: 'primevideo', title: 'Prime Video', app: 'PrimeVideo', color: '#1399FF' },
	{ key: 'disneyplus', title: 'Disney+', app: 'Disney+', color: '#2B6BFF' },
	{ key: 'googlechrome', title: 'Chrome', app: 'chrome' },
	{ key: 'firefoxbrowser', title: 'Firefox', app: 'firefox' },
	{ key: 'microsoftedge', title: 'Edge', app: 'msedge', color: '#0FA5D8' },
	{ key: 'brave', title: 'Brave', app: 'brave' },
	{ key: 'opera', title: 'Opera', app: 'opera' },
	{ key: 'operagx', title: 'Opera GX', app: 'Opera GX' },
	{ key: 'vivaldi', title: 'Vivaldi', app: 'vivaldi' },
	{ key: 'arc', title: 'Arc', app: 'Arc' },
	{ key: 'discord', title: 'Discord', app: 'Discord' },
	{ key: 'microsoftteams', title: 'Teams', app: 'ms-teams', color: '#7B83EB' },
	{ key: 'zoom', title: 'Zoom', app: 'Zoom' },
	{ key: 'slack', title: 'Slack', app: 'slack', color: '#E01E5A' },
	{ key: 'skype', title: 'Skype', app: 'Skype', color: '#00AFF0' },
	{ key: 'whatsapp', title: 'WhatsApp', app: 'WhatsApp' },
	{ key: 'telegram', title: 'Telegram', app: 'Telegram' },
	{ key: 'teamspeak', title: 'TeamSpeak', app: 'ts3client_win64' },
	{ key: 'obsstudio', title: 'OBS Studio', app: 'obs64', color: '#C8CDD6' },
	{ key: 'vmix', title: 'vMix', app: 'vMix64', color: '#2D9CDB' },
	{ key: 'streamlabs', title: 'Streamlabs', app: 'Streamlabs OBS' },
	{ key: 'voicemod', title: 'Voicemod', app: 'Voicemod', color: '#00E5E5' },
	{ key: 'ndi', title: 'NDI Studio Monitor', app: 'Studio Monitor', color: '#8B5CF6' },
	{ key: 'resolume', title: 'Resolume', app: 'Arena', color: '#E6397F' },
	{ key: 'propresenter', title: 'ProPresenter', app: 'ProPresenter', color: '#F47B20' },
	{ key: 'microsoftpowerpoint', title: 'PowerPoint', app: 'POWERPNT', color: '#D24726' },
	{ key: 'abletonlive', title: 'Ableton Live', app: 'Ableton Live', color: '#C8CDD6' },
	{ key: 'reaper', title: 'Reaper', app: 'reaper', color: '#4CAF50' },
	{ key: 'steam', title: 'Steam', app: 'steam', color: '#66C0F4' },
	{ key: 'epicgames', title: 'Epic Games', app: 'EpicGamesLauncher', color: '#C8CDD6' },
	{ key: 'battledotnet', title: 'Battle.net', app: 'Battle.net' },
	{ key: 'riotgames', title: 'Riot Client', app: 'RiotClientServices' },
	{ key: 'minecraft', title: 'Minecraft', app: 'javaw', color: '#5AA53A' },
	{ key: 'roblox', title: 'Roblox', app: 'RobloxPlayerBeta', color: '#C8CDD6' },
	{ key: 'xbox', title: 'Xbox', app: 'XboxPcApp', color: '#107C10' },
	// Not apps of the catalogue: the master volume, Windows' own sounds and the fallback.
	{ key: 'master', title: 'Master volume', color: '#4DA3FF' },
	{ key: 'system', title: 'System Sounds', app: 'System Sounds', color: '#A08CFF' },
	{ key: 'generic', title: 'Application', color: '#9AA0AA' },
]

// Halo colours for apps without an icon, picked from the app name.
const GENERIC_COLORS = ['#4DA3FF', '#FF7A59', '#34C759', '#FFB020', '#BF5AF2', '#FF4F8B']

const MUTE_BADGE = `<circle cx="12" cy="12" r="11.500" fill="#FF3B30"/>
<path d="M5.500 10v4h2.600l3.400 3V7L8.100 10z" fill="#fff"/>
<path d="M14.300 9.800l4.400 4.400M18.700 9.800l-4.400 4.400" fill="none" stroke="#fff" stroke-width="1.700" stroke-linecap="round"/>`

const bySlug = new Map(
	Object.values(simpleIcons)
		.filter((icon) => icon && icon.slug)
		.map((icon) => [icon.slug, icon])
)

function png(svg, size) {
	const resvg = new Resvg(svg, {
		fitTo: { mode: 'width', value: size },
		font: { loadSystemFonts: true, defaultFontFamily: 'Segoe UI' },
	})
	return 'data:image/png;base64,' + Buffer.from(resvg.render().asPng()).toString('base64')
}

const glyphPng = (inner, size = GLYPH_SIZE) =>
	png(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="${size}" height="${size}">${inner}</svg>`, size)

// Dark tile with a soft glow of the colour behind the icon.
const haloPng = (color) =>
	png(
		`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96" width="${HALO_SIZE}" height="${HALO_SIZE}">
<defs><radialGradient id="g" cx="50%" cy="46%" r="75%"><stop offset="0" stop-color="${color}" stop-opacity=".42"/><stop offset="1" stop-color="${color}" stop-opacity="0"/></radialGradient></defs>
<rect width="96" height="96" fill="#0B0B0F"/><rect width="96" height="96" fill="url(#g)"/></svg>`,
		HALO_SIZE
	)

const icons = {}
for (const { key, title, app, color } of APPS) {
	const simple = bySlug.get(key)
	const inner = simple ? `<path d="${simple.path}" fill="#fff"/>` : CUSTOM_GLYPHS[key]
	if (!inner) throw new Error(`No glyph for "${key}": not in Simple Icons and not in custom-icons.mjs`)
	const accent = (color ?? `#${simple.hex}`).toUpperCase()
	icons[key] = { title, ...(app ? { app } : {}), color: accent, glyph: glyphPng(inner), halo: haloPng(accent) }
}

const genericHalos = GENERIC_COLORS.map((color) => ({ color, halo: haloPng(color) }))

const output = `// Generated by tools/build-icons.mjs (yarn icons). Do not edit by hand.
// Glyphs from Simple Icons (CC0) and tools/custom-icons.mjs.

export const ICONS = ${JSON.stringify(icons, null, '\t')}

export const GENERIC_HALOS = ${JSON.stringify(genericHalos, null, '\t')}

export const MUTE_BADGE = ${JSON.stringify(glyphPng(MUTE_BADGE, BADGE_SIZE))}
`
const target = fileURLToPath(new URL('../icons.generated.js', import.meta.url))
writeFileSync(target, output)
console.log(`${Object.keys(icons).length} icons, ${Math.round(output.length / 1024)} KB -> ${target}`)

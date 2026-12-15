// Glyphs for brands that Simple Icons does not carry, drawn by hand in the same style:
// 24x24 viewBox, white, no background. They are simplified evocations, not official logos.

const stroke = (width = 2) =>
	`fill="none" stroke="#fff" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"`
const SMILE = `<path d="M3 19.200c5.500 3 12.500 3 18 0" ${stroke(1.8)}/><path d="M18.600 17.700l2.700 1.300-1.300 2.600" ${stroke(1.6)}/>`
const text = (value, size, y, extra = '') =>
	`<text x="12" y="${y}" text-anchor="middle" font-family="Segoe UI, Arial, sans-serif" font-weight="800" font-size="${size}" fill="#fff" ${extra}>${value}</text>`

export const CUSTOM_GLYPHS = {
	amazonmusic: `<path d="M9.500 13.500V4.500l8-1.800v8.800" ${stroke(1.8)}/><circle cx="7.600" cy="13.500" r="2.100" fill="#fff"/><circle cx="15.600" cy="11.500" r="2.100" fill="#fff"/>${SMILE}`,
	qobuz: `<circle cx="11" cy="11" r="8" ${stroke(2.2)}/><circle cx="11" cy="11" r="2.300" fill="#fff"/><path d="M16.800 16.800l4.700 4.700" ${stroke(2.8)}/>`,
	musicbee: `<path d="M12 2.300l8.400 4.850v9.700L12 21.700l-8.400-4.850v-9.700z" ${stroke(1.8)}/><path d="M11 15.300V8.300l4.400-1.200v6.600" ${stroke(1.6)}/><circle cx="9.500" cy="15.300" r="1.600" fill="#fff"/><circle cx="13.900" cy="13.700" r="1.600" fill="#fff"/>`,
	windowsmediaplayer: `<circle cx="12" cy="12" r="9.500" ${stroke(2)}/><path d="M10 7.600v8.800l6.800-4.400z" fill="#fff"/>`,
	primevideo: `<path d="M9 3.500v10.500l9-5.250z" fill="#fff"/>${SMILE}`,
	disneyplus: `<path d="M2.500 12.500C6 5.500 16 3.500 21.500 9" ${stroke(1.8)}/><path d="M17.500 12.500v7.500M13.750 16.250h7.500" ${stroke(2.4)}/><path d="M4 14.500v5.500h2.200a2.750 2.750 0 000-5.500z" ${stroke(1.8)}/>`,
	microsoftedge: `<path d="M4 12.500h16.500C20.500 7 17 3 12 3a9 9 0 100 18c3 0 5.600-1.300 7.300-3.500" ${stroke(2.6)}/>`,
	microsoftteams: `<path fill="#fff" fill-rule="evenodd" d="M4 7h7a2 2 0 012 2v7a2 2 0 01-2 2H4a2 2 0 01-2-2V9a2 2 0 012-2zm.8 3.200v1.500h1.900V16h1.600v-4.300h1.900v-1.500z"/><circle cx="17.500" cy="6.300" r="2.500" fill="#fff"/><path fill="#fff" d="M14.800 10.300h5.700A1.500 1.500 0 0122 11.800v3.700a4 4 0 01-7.200 2.400z"/>`,
	slack: `<g fill="#fff"><rect x="8.500" y="2" width="3" height="8.500" rx="1.500"/><rect x="12.500" y="13.500" width="3" height="8.500" rx="1.500"/><rect x="2" y="12.500" width="8.500" height="3" rx="1.500"/><rect x="13.500" y="8.500" width="8.500" height="3" rx="1.500"/><circle cx="4.300" cy="9.900" r="1.600"/><circle cx="14.100" cy="4.300" r="1.600"/><circle cx="19.700" cy="14.100" r="1.600"/><circle cx="9.900" cy="19.700" r="1.600"/></g>`,
	skype: `<circle cx="12" cy="12" r="9.500" ${stroke(2)}/><path d="M15.500 8.800C15 7.600 13.700 7 12 7c-2 0-3.500 1-3.500 2.500 0 3.500 7.200 1.500 7.200 5 0 1.600-1.600 2.500-3.700 2.500-1.900 0-3.300-.7-3.800-2" ${stroke(2.2)}/>`,
	vmix: text('vMix', 9.6, 15.3, 'font-style="italic"'),
	voicemod: `<path d="M1.800 7.500h3.700l4 7.200 3-5.400 3.100 5.400 2-3.400 4.600 5.200" fill="none" stroke="#fff" stroke-width="2.200" stroke-linejoin="miter" stroke-linecap="butt"/>`,
	resolume: `<g ${stroke(1.6)}><rect x="2.500" y="4" width="5.500" height="7" rx="1.200"/><rect x="16" y="4" width="5.500" height="7" rx="1.200"/><rect x="2.500" y="13" width="5.500" height="7" rx="1.200"/><rect x="9.250" y="13" width="5.500" height="7" rx="1.200"/><rect x="16" y="13" width="5.500" height="7" rx="1.200"/></g><rect x="9.250" y="4" width="5.500" height="7" rx="1.200" fill="#fff"/>`,
	propresenter: `<rect x="2" y="4.500" width="20" height="15" rx="3.500" ${stroke(1.8)}/>${text('Pro', 8.6, 15)}`,
	microsoftpowerpoint: `<circle cx="12" cy="12" r="9.500" ${stroke(2)}/><path d="M9.500 17V7.500h3.300a3 3 0 010 6H9.500" ${stroke(2.2)}/>`,
	abletonlive: `<g fill="#fff"><rect x="2" y="5" width="1.700" height="14"/><rect x="5.100" y="5" width="1.700" height="14"/><rect x="8.200" y="5" width="1.700" height="14"/><rect x="11.300" y="5" width="1.700" height="14"/><rect x="14.500" y="5" width="7.500" height="1.700"/><rect x="14.500" y="9.100" width="7.500" height="1.700"/><rect x="14.500" y="13.200" width="7.500" height="1.700"/><rect x="14.500" y="17.300" width="7.500" height="1.700"/></g>`,
	reaper: `<circle cx="12" cy="12" r="9.500" ${stroke(2)}/><path d="M5.500 12h1.700l1.500-3.500 2.300 7.500 2.300-9.500 2 7.500 1.400-2h1.800" ${stroke(1.6)}/>`,
	minecraft: `<path fill="#fff" fill-rule="evenodd" d="M2 2h20v20H2zM4.500 7v5h5V7zm10 0v5h5V7zm-5 5v2.500H7V22h2.500v-2.500h5V22H17v-7.500h-2.500V12z"/>`,
	xbox: `<circle cx="12" cy="12" r="9.500" ${stroke(2)}/><path d="M5.800 18c1.400-4.300 3.700-7.700 6.200-9.800 2.500 2.100 4.800 5.500 6.200 9.800" ${stroke(2)}/><path d="M8 4.700c1.500.3 2.800 1 4 2 1.200-1 2.500-1.700 4-2" ${stroke(2)}/>`,
	master: `<path d="M3 9.500v5h3.500l4.500 4v-13l-4.500 4z" fill="#fff"/><path d="M14.500 9a4 4 0 010 6M17 6.300a7.800 7.800 0 010 11.400" ${stroke(1.8)}/>`,
	system: `<path d="M6 16.500V11a6 6 0 0112 0v5.500l1.500 2h-15z" ${stroke(1.8)}/><path d="M10 20.700a2 2 0 004 0" ${stroke(1.8)}/>`,
	generic: `<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.500v3" ${stroke(2.2)}/>`,
}

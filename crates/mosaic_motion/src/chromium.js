// Makes `chromium.txt`: how far Chromium is along cubic-bezier curves at 21 times. Run it with
// `NODE_PATH=$(npm root -g) node chromium.js > chromium.txt`.
const { chromium } = require('playwright');

const named = [
	[0.25, 0.1, 0.25, 1],
	[0.42, 0, 1, 1],
	[0, 0, 0.58, 1],
	[0.42, 0, 0.58, 1],
	[0.16, 1, 0.3, 1],
	[0.65, 0, 0.35, 1],
	[0, 0, 1, 1],
	// Corners, where Newton's method has nothing to go by, and values beyond the end.
	[0, 1, 0, 1],
	[1, 0, 1, 0],
	[0, 0, 0, 1],
	[1, 0, 0, 1],
	[0, 1, 1, 0],
	[1, 1, 0, 0],
	[0.68, -0.6, 0.32, 1.6],
	[0.5, 3, 0.5, -2],
];
let seed = 1;
const random = () => {
	seed = (seed * 48271) % 2147483647;
	return seed / 2147483647;
};
const step = (from, to) => Math.round((from + random() * (to - from)) * 100) / 100;
while (named.length < 70) named.push([step(0, 1), step(-1, 2), step(0, 1), step(-1, 2)]);

(async () => {
	const browser = await chromium.launch();
	const page = await browser.newPage();
	const lines = await page.evaluate((curves) => {
		const lines = [];
		for (const curve of curves) {
			const easing = `cubic-bezier(${curve.join(', ')})`;
			const animation = document.body.animate([], { duration: 1000, easing, fill: 'both' });
			animation.pause();
			const values = [];
			for (let at = 0; at <= 1000; at += 50) {
				animation.currentTime = at;
				values.push(Number(animation.effect.getComputedTiming().progress.toFixed(7)));
			}
			lines.push([...curve, ...values].join(' '));
		}
		return lines;
	}, named);
	console.log('# Four numbers of a curve, then its progress at 0, 0.05, 0.1 and so on up to 1, by Chromium.');
	console.log(lines.join('\n'));
	await browser.close();
})();

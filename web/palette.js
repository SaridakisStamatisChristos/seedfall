// Two charts, as on a ship's bridge: day paper and night screen.

export const INKS = [
  '#c8452d', '#2f7f86', '#d99a1c', '#5b5ea6', '#6c9a3b', '#a8487f', '#3f78b8', '#b8683a',
  '#1f8a5f', '#8a5fb0', '#c77f8f', '#77763a', '#4aa3b5', '#e0703f', '#7b4b3a', '#9fb02f',
];

const DAY = {
  deep: '#e3edf1', mid: '#cbe0ea', shallow: '#a5cce0', depth: '#7fa9c0', coast: '#2b3a42',
  land: '#f3e4b8', green: '#d8dcA4', sand: '#f8ecc9', ice: '#fbfbf6', rock: '#d9cba6',
  river: '#5b97b8', ink: '#16232b', halo: '#f8f1da', water: '#3f7592', mark: '#b01670', grid: '#6f93a6',
  tint: 0.46, edge: 0.82, shade: 0.5,
};
const NIGHT = {
  deep: '#0c1720', mid: '#112431', shallow: '#183547', depth: '#28506a', coast: '#8fa7b0',
  land: '#3b3626', green: '#343a26', sand: '#454029', ice: '#59636a', rock: '#322e24',
  river: '#3f7896', ink: '#eef0e6', halo: '#14191b', water: '#6fa3bd', mark: '#ff62b4', grid: '#3c5a6b',
  tint: 0.5, edge: 0.85, shade: 0.55,
};

const dark = matchMedia('(prefers-color-scheme: dark)');
export const isNight = () => {
  const set = document.documentElement.dataset.theme;
  return set ? set === 'night' : dark.matches;
};
export const chart = () => (isNight() ? NIGHT : DAY);
export const onSchemeChange = (fn) => dark.addEventListener('change', fn);
export const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

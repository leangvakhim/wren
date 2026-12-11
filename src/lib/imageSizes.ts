import type { PaneConfig } from './types';

/**
 * Illustrate mode's sizes (the size menu in the message box). The AI gets
 * them as a "(Wren image settings: …)" note in front of each message, and
 * Wren's exporter (src-tauri/src/images.rs) reads the size back from the
 * SVG: width/height in inches + a viewBox in output pixels.
 *
 * Journal rules were checked on 2026-12-11 (publishers change them; the menu
 * says to check the journal's own page).
 */
export type Unit = 'px' | 'mm' | 'in';

export interface SizePreset {
  id: string;
  group: 'Journals' | 'Paper figures' | 'Posters & print' | 'Screens & social' | 'Icons & logos';
  name: string;
  w: number;
  h: number;
  unit: Unit;
  dpi: number;
  /** Rules the AI must follow (sent with the size). */
  rules?: string;
  /** May the AI use an image model by default? Journal sizes start with no. */
  aiPictures: boolean;
  /** The publisher's AI-image rule, shown in the menu and sent to the AI. */
  policy?: string;
}

const ELSEVIER_POLICY = 'Elsevier (policy updated June 2026): general-purpose generative AI image tools must not be used to create graphical abstracts.';
const JOURNAL_POLICY = "Many journals restrict AI-generated images. Check the journal's AI policy before turning AI pictures on, and disclose AI help.";

export const SIZE_PRESETS: SizePreset[] = [
  {
    id: 'elsevier-ga',
    group: 'Journals',
    name: 'Elsevier graphical abstract',
    w: 1328,
    h: 531,
    unit: 'px',
    dpi: 300,
    rules: 'Elsevier: at least 1328 × 531 px (w × h) at 300 dpi, or bigger in the same 5:2 shape. ScienceDirect shows it in a 500 × 200 px box, so use few, large labels. Fonts: Arial or Times. A clear start and end, read left to right or top to bottom.',
    aiPictures: false,
    policy: ELSEVIER_POLICY,
  },
  {
    id: 'cell-ga',
    group: 'Journals',
    name: 'Cell Press graphical abstract',
    w: 1200,
    h: 1200,
    unit: 'px',
    dpi: 300,
    rules: 'Cell Press: an exact square of 1200 × 1200 px at 300 dpi, one single panel, Arial 12-16 pt (some journals such as Chem and Matter also allow Avenir).',
    aiPictures: false,
    policy: `Cell Press is part of Elsevier. ${ELSEVIER_POLICY}`,
  },
  {
    id: 'acs-toc',
    group: 'Journals',
    name: 'ACS TOC graphic',
    w: 3.25,
    h: 1.75,
    unit: 'in',
    dpi: 300,
    rules: 'ACS: at most 3.25 × 1.75 in (8.25 × 4.45 cm) at actual size, colour at 300 dpi, sans-serif labels of 8 pt (never under 6 pt). Some ACS journals use another size (e.g. ACS Energy Letters 3 × 2 in).',
    aiPictures: false,
    policy: 'ACS (since December 2024): AI-generated images are not allowed in TOC graphics; the graphic must be made by the authors.',
  },
  {
    id: 'mdpi-ga',
    group: 'Journals',
    name: 'MDPI graphical abstract',
    w: 2200,
    h: 1120,
    unit: 'px',
    dpi: 300,
    rules: 'MDPI: at least 1100 × 560 px (w × h), at most 5500 × 2800 px. No blank space around it, no "Graphical Abstract" heading, never stretched.',
    aiPictures: false,
    policy: JOURNAL_POLICY,
  },
  {
    id: 'figure-1col',
    group: 'Paper figures',
    name: 'Figure, 1 column',
    w: 89,
    h: 70,
    unit: 'mm',
    dpi: 300,
    rules: 'A single-column journal figure (89 mm wide, e.g. Nature). The height may change. Text 5-7 pt at final size, lines at least 0.5 pt.',
    aiPictures: false,
    policy: JOURNAL_POLICY,
  },
  {
    id: 'figure-2col',
    group: 'Paper figures',
    name: 'Figure, 2 columns',
    w: 183,
    h: 110,
    unit: 'mm',
    dpi: 300,
    rules: 'A double-column journal figure (183 mm wide, e.g. Nature). The height may change. Text 5-7 pt at final size, lines at least 0.5 pt.',
    aiPictures: false,
    policy: JOURNAL_POLICY,
  },
  { id: 'a0-portrait', group: 'Posters & print', name: 'Poster A0, portrait', w: 841, h: 1189, unit: 'mm', dpi: 150, rules: 'Conference poster. Title at least 72 pt, body text at least 24 pt, readable from 2-3 m.', aiPictures: true },
  { id: 'a0-landscape', group: 'Posters & print', name: 'Poster A0, landscape', w: 1189, h: 841, unit: 'mm', dpi: 150, rules: 'Conference poster. Title at least 72 pt, body text at least 24 pt, readable from 2-3 m.', aiPictures: true },
  { id: 'a1-portrait', group: 'Posters & print', name: 'Poster A1, portrait', w: 594, h: 841, unit: 'mm', dpi: 200, rules: 'Poster. Title at least 60 pt, body text at least 20 pt.', aiPictures: true },
  { id: 'poster-48x36', group: 'Posters & print', name: 'Poster 48 × 36 in', w: 48, h: 36, unit: 'in', dpi: 150, rules: 'US conference poster, landscape. Title at least 72 pt, body text at least 24 pt.', aiPictures: true },
  { id: 'a4', group: 'Posters & print', name: 'A4 page / infographic', w: 210, h: 297, unit: 'mm', dpi: 300, aiPictures: true },
  { id: 'letter', group: 'Posters & print', name: 'US Letter page', w: 8.5, h: 11, unit: 'in', dpi: 300, aiPictures: true },
  { id: 'slide', group: 'Screens & social', name: 'Slide 16:9', w: 1920, h: 1080, unit: 'px', dpi: 144, aiPictures: true },
  { id: 'square', group: 'Screens & social', name: 'Square post', w: 1080, h: 1080, unit: 'px', dpi: 144, aiPictures: true },
  { id: 'story', group: 'Screens & social', name: 'Story / tall infographic', w: 1080, h: 1920, unit: 'px', dpi: 144, aiPictures: true },
  { id: 'banner', group: 'Screens & social', name: 'Banner (LinkedIn, X)', w: 1500, h: 500, unit: 'px', dpi: 144, rules: 'Keep faces, logos and text inside the middle 80% (profile pictures and buttons cover the edges).', aiPictures: true },
  { id: 'thumbnail', group: 'Screens & social', name: 'Video thumbnail', w: 1280, h: 720, unit: 'px', dpi: 144, aiPictures: true },
  { id: 'app-icon', group: 'Icons & logos', name: 'App icon', w: 1024, h: 1024, unit: 'px', dpi: 144, rules: 'Must read at 16 px too: one simple shape, no small text.', aiPictures: true },
  { id: 'logo', group: 'Icons & logos', name: 'Logo', w: 1000, h: 1000, unit: 'px', dpi: 300, rules: 'Simple geometric construction, two or three colours, also works in one colour; transparent background (no background rect).', aiPictures: false },
];

export const DEFAULT_CUSTOM: NonNullable<PaneConfig['imageCustom']> = { w: 1600, h: 900, unit: 'px', dpi: 300 };
export const DPI_CHOICES = [150, 300, 600];

export const presetById = (id: string | undefined) => SIZE_PRESETS.find((p) => p.id === id);

/** Output pixels of a size. */
export function pixels(w: number, h: number, unit: Unit, dpi: number): { w: number; h: number } {
  const f = unit === 'px' ? 1 : unit === 'mm' ? dpi / 25.4 : dpi;
  return { w: Math.max(1, Math.round(w * f)), h: Math.max(1, Math.round(h * f)) };
}

const trim = (n: number, d = 2) => String(Number(n.toFixed(d)));

/** The size the pane uses, or null for 'auto'. */
export function currentSize(c: PaneConfig): { name: string; w: number; h: number; unit: Unit; dpi: number; preset: SizePreset | null } | null {
  if (c.imageSize === 'custom') {
    const x = { ...DEFAULT_CUSTOM, ...c.imageCustom };
    return { name: 'Custom size', ...x, preset: null };
  }
  const p = presetById(c.imageSize);
  return p ? { name: p.name, w: p.w, h: p.h, unit: p.unit, dpi: p.dpi, preset: p } : null;
}

/** May the AI paint pictures with an image model in this pane? */
export function aiPicturesOn(c: PaneConfig): boolean {
  if (c.imageAi != null) return c.imageAi;
  return currentSize(c)?.preset?.aiPictures ?? true;
}

/** Short text for the chip: "Elsevier graphical abstract · 1328 × 531". */
export function sizeLabel(c: PaneConfig): string {
  const s = currentSize(c);
  if (!s) return 'Size: automatic';
  const px = pixels(s.w, s.h, s.unit, s.dpi);
  return `${s.name} · ${px.w} × ${px.h}`;
}

/** The note sent in front of each message in Illustrate mode. */
export function imageNote(c: PaneConfig): string {
  const ai = aiPicturesOn(c);
  const pictures = ai
    ? 'AI pictures are ON: hybrid (layout, text, numbers and arrows in SVG; pictorial parts from your image-generation tool if you have one, saved in images/assets/).'
    : "AI pictures are OFF: draw every element as vector SVG and don't use any image-generation tool.";
  const s = currentSize(c);
  if (!s) return `(Wren image settings: size: choose one that fits the request, at 300 dpi. ${pictures})`;
  const px = pixels(s.w, s.h, s.unit, s.dpi);
  const win = px.w / s.dpi;
  const hin = px.h / s.dpi;
  const parts = [
    `${s.name}: ${px.w} × ${px.h} px at ${s.dpi} dpi = ${trim(win)} × ${trim(hin)} in (${trim(win * 2.54, 1)} × ${trim(hin * 2.54, 1)} cm).`,
    `Root element: width="${trim(win, 4)}in" height="${trim(hin, 4)}in" viewBox="0 0 ${px.w} ${px.h}" (1 pt of text = ${trim(s.dpi / 72)} units).`,
  ];
  if (s.preset?.rules) parts.push(`Rules: ${s.preset.rules}`);
  if (s.preset?.policy) parts.push(`AI image policy: ${s.preset.policy}`);
  parts.push(pictures);
  return `(Wren image settings: ${parts.join(' ')})`;
}

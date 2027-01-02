// Resizing a crop box by one of its 8 handles. Used by the Trim window and the
// image editor, so both feel the same. No DOM in here.
//
// o: the box when the drag began { x, y, w, h }, in the picture's pixels.
// handle: "n", "ne", "e", … (the sides that follow the pointer).
// dx, dy: how far the pointer has moved since, in the same pixels.
// W, H: the picture. ratio: width / height to keep, 0 for any shape.
// both: the opposite side moves the same distance the other way (Ctrl / ⌘).
// min: the smallest side.
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

export function resizeCrop(o, handle, dx, dy, { W, H, ratio = 0, both = false, min = 16 }) {
  const sx = handle.includes("e") ? 1 : handle.includes("w") ? -1 : 0;
  const sy = handle.includes("s") ? 1 : handle.includes("n") ? -1 : 0;
  const cx = o.x + o.w / 2, cy = o.y + o.h / 2, k = both ? 2 : 1;
  // The most room there is: up to the picture's edge, or to the nearer one when both sides move.
  const room = (s, a, len, c, full) => (!s ? full : both ? 2 * Math.min(c, full - c) : s > 0 ? full - a : a + len);
  const maxW = room(sx, o.x, o.w, cx, W), maxH = room(sy, o.y, o.h, cy, H);
  const minW = Math.min(min, o.w), minH = Math.min(min, o.h);
  let w = o.w + sx * dx * k, h = o.h + sy * dy * k;
  if (ratio) {
    // A corner follows the pointer along the diagonal; a side sets the size on its own.
    if (sx && sy) w = (w + h * ratio) / 2;
    else if (sy) w = h * ratio;
    w = clamp(w, Math.max(minW, minH * ratio), Math.min(maxW, maxH * ratio));
    h = w / ratio;
  } else {
    w = clamp(w, minW, maxW);
    h = clamp(h, minH, maxH);
  }
  // The side across from the handle stays put, unless both move; a side that only follows
  // the shape grows around the middle and slides along when it meets the picture's edge.
  const place = (s, a, len, c, now, full) => clamp(!s || both ? c - now / 2 : s > 0 ? a : a + len - now, 0, Math.max(0, full - now));
  return { x: place(sx, o.x, o.w, cx, w, W), y: place(sy, o.y, o.h, cy, h, H), w, h };
}

/** The handles that move: the one held and, with `both`, those on the other side. */
export function movingHandles(handle, both) {
  if (!both) return [handle];
  const flip = { n: "s", s: "n", e: "w", w: "e" };
  if (handle.length === 1) return [handle, flip[handle]];
  return ["nw", "ne", "sw", "se"];
}

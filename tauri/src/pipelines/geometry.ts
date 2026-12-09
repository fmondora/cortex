// Board geometry (T7, moved out in T22e so the States view shares it): the arrows between boxes.

export type Box = { x: number; y: number; w: number; h: number }
type Pt = [number, number]

function cubic(p0: Pt, c1: Pt, c2: Pt, p3: Pt, t: number): Pt {
  const u = 1 - t
  const f = (i: 0 | 1) => u * u * u * p0[i] + 3 * u * u * t * c1[i] + 3 * u * t * t * c2[i] + t * t * t * p3[i]
  return [f(0), f(1)]
}

/** Handoffs go side to side; challenges leave from the top or the bottom, and long ones pass below. */
export function route(kind: 'handoff' | 'challenge', a: Box, b: Box, bottom: number, colw: number) {
  const ac: Pt = [a.x + a.w / 2, a.y + a.h / 2]
  const bc: Pt = [b.x + b.w / 2, b.y + b.h / 2]
  let p0: Pt, p3: Pt, c1: Pt, c2: Pt
  if (kind === 'handoff') {
    const dx = bc[0] - ac[0]
    const dy = bc[1] - ac[1]
    if (Math.abs(dx) >= Math.abs(dy)) {
      const sx = Math.sign(dx) || 1
      p0 = [ac[0] + (sx * a.w) / 2, ac[1]]
      p3 = [bc[0] - (sx * b.w) / 2, bc[1]]
      const k = Math.max(24, Math.abs(p3[0] - p0[0]) / 2)
      c1 = [p0[0] + sx * k, p0[1]]
      c2 = [p3[0] - sx * k, p3[1]]
    } else {
      const sy = Math.sign(dy) || 1
      p0 = [ac[0], ac[1] + (sy * a.h) / 2]
      p3 = [bc[0], bc[1] - (sy * b.h) / 2]
      const k = Math.max(20, Math.abs(p3[1] - p0[1]) / 2)
      c1 = [p0[0], p0[1] + sy * k]
      c2 = [p3[0], p3[1] - sy * k]
    }
  } else if (Math.abs(bc[0] - ac[0]) <= colw + 1) {
    const up = bc[1] <= ac[1]
    p0 = [ac[0] + 26, up ? a.y : a.y + a.h]
    p3 = [bc[0] + 26, up ? b.y + b.h : b.y]
    c1 = [p0[0] + 30, p0[1] + (up ? -22 : 22)]
    c2 = [p3[0] + 30, p3[1] + (up ? 22 : -22)]
  } else {
    p0 = [ac[0], a.y + a.h]
    p3 = [bc[0] + 24, b.y + b.h]
    c1 = [p0[0], bottom + 70]
    c2 = [p3[0], bottom]
  }
  return { d: `M${p0[0]},${p0[1]} C${c1[0]},${c1[1]} ${c2[0]},${c2[1]} ${p3[0]},${p3[1]}`, mid: cubic(p0, c1, c2, p3, 0.5) }
}

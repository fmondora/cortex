import '@testing-library/jest-dom/vitest'
import { cleanup, configure } from '@testing-library/react'
import { afterEach } from 'vitest'

afterEach(() => cleanup())

// `waitFor`/`findBy` aspettano solo quanto serve: il limite predefinito (1 s) non bastava sotto
// carico (es. Spotlight che reindicizza node_modules dopo `npm ci`) a caricare i chunk lazy come
// l'editor delle note. I tempi da rispettare stanno nei bench, non qui.
configure({ asyncUtilTimeout: 10_000 })

// CodeMirror misura il testo con Range: jsdom non ha i rettangoli.
const noRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList
const zeroRect = () => ({ x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON: () => ({}) }) as DOMRect
if (typeof Range !== 'undefined') {
  Range.prototype.getClientRects ??= noRects
  Range.prototype.getBoundingClientRect ??= zeroRect
}

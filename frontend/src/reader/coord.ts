// 内容坐标的唯一拼装与解析实现。
//
// 格式：
// - PDF：`页码:页内比例`（比例 4 位小数）
// - TXT：`章节号:章内字符偏移`
// - EPUB：走 cfi，原样存取，不经过这里
//
// 阅读引擎各处都要拆同一串字符，
// 规则只能有一份，否则某处改了分隔符或精度，另一处就读不懂。

export interface ParsedCoord {
  /** 前半段：PDF 页码 / TXT 章节号 */
  head: number
  /** 后半段：页内比例 / 章内偏移；没有冒号或后半段不是数字时为 null */
  tail: number | null
}

/** PDF 坐标 */
export function pageCoord(page: number, ratio: number): string {
  return `${page}:${ratio.toFixed(4)}`
}

/** TXT 坐标 */
export function chapterCoord(chapterNo: number, offset: number): string {
  return `${chapterNo}:${offset}`
}

/** 解析 `头[:尾]`；头必须是数字，否则视为无效坐标 */
export function parseCoord(coord: string): ParsedCoord | null {
  const s = coord.trim()
  if (!s) return null
  const sep = s.indexOf(':')
  const head = parseInt(sep >= 0 ? s.slice(0, sep) : s, 10)
  if (Number.isNaN(head)) return null
  if (sep < 0) return { head, tail: null }
  const tail = parseFloat(s.slice(sep + 1))
  return { head, tail: Number.isFinite(tail) ? tail : null }
}

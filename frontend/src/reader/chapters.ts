// 章节显示名的唯一实现。
//
// 目录要给章节一个标题：没有标题的条目用编号兜底。

/** 标题为空时退化为编号。 */
export function chapterLabel(title: string | null | undefined, no: number): string {
  const trimmed = title?.trim()
  return trimmed ? trimmed : `Chapter ${no}`
}

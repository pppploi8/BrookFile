import { marked } from 'marked'
import DOMPurify from 'dompurify'
import hljs from 'highlight.js/lib/core'
import hljsJavascript from 'highlight.js/lib/languages/javascript'
import hljsTypescript from 'highlight.js/lib/languages/typescript'
import hljsPython from 'highlight.js/lib/languages/python'
import hljsRust from 'highlight.js/lib/languages/rust'
import hljsSql from 'highlight.js/lib/languages/sql'
import hljsXml from 'highlight.js/lib/languages/xml'
import hljsCss from 'highlight.js/lib/languages/css'
import hljsJson from 'highlight.js/lib/languages/json'
import hljsBash from 'highlight.js/lib/languages/bash'
import hljsShell from 'highlight.js/lib/languages/shell'
import hljsJava from 'highlight.js/lib/languages/java'
import hljsCpp from 'highlight.js/lib/languages/cpp'
import hljsC from 'highlight.js/lib/languages/c'
import hljsGo from 'highlight.js/lib/languages/go'
import hljsYaml from 'highlight.js/lib/languages/yaml'
import hljsMarkdown from 'highlight.js/lib/languages/markdown'
import hljsPlaintext from 'highlight.js/lib/languages/plaintext'
import hljsDiff from 'highlight.js/lib/languages/diff'
import hljsIni from 'highlight.js/lib/languages/ini'
import hljsDockerfile from 'highlight.js/lib/languages/dockerfile'

hljs.registerLanguage('javascript', hljsJavascript)
hljs.registerLanguage('js', hljsJavascript)
hljs.registerLanguage('typescript', hljsTypescript)
hljs.registerLanguage('ts', hljsTypescript)
hljs.registerLanguage('python', hljsPython)
hljs.registerLanguage('py', hljsPython)
hljs.registerLanguage('rust', hljsRust)
hljs.registerLanguage('sql', hljsSql)
hljs.registerLanguage('html', hljsXml)
hljs.registerLanguage('xml', hljsXml)
hljs.registerLanguage('css', hljsCss)
hljs.registerLanguage('json', hljsJson)
hljs.registerLanguage('bash', hljsBash)
hljs.registerLanguage('shell', hljsShell)
hljs.registerLanguage('sh', hljsShell)
hljs.registerLanguage('java', hljsJava)
hljs.registerLanguage('cpp', hljsCpp)
hljs.registerLanguage('c', hljsC)
hljs.registerLanguage('go', hljsGo)
hljs.registerLanguage('yaml', hljsYaml)
hljs.registerLanguage('yml', hljsYaml)
hljs.registerLanguage('markdown', hljsMarkdown)
hljs.registerLanguage('md', hljsMarkdown)
hljs.registerLanguage('plaintext', hljsPlaintext)
hljs.registerLanguage('text', hljsPlaintext)
hljs.registerLanguage('diff', hljsDiff)
hljs.registerLanguage('ini', hljsIni)
hljs.registerLanguage('dockerfile', hljsDockerfile)

// 位置标记协议：`[121 / 297](bf-pos:121%3A0.35)`，coord 已 encodeURIComponent。
// 渲染成不带 href 的元素——自定义协议会被 DOMPurify 的 URI 白名单剥掉，用 data-* 才稳。
const POS_SCHEME = 'bf-pos:'
/** 位置标记的类名：渲染方与点击处理方共用，避免选择器各写一份 */
export const NOTE_POS_CLASS = 'bf-note-pos'
/** 阅读笔记的资产目录：截图以 `assets/{名}` 引用，实体落在笔记同级的这个子目录 */
export const NOTE_ASSET_DIR = 'assets'

function escapeAttr(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/"/g, '&quot;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
}

/**
 * 把正文里的资产引用（`assets/{名}`）换成可访问 URL，图片与普通链接两类都处理。
 * resolve 返回 null 时保持原样——渲染结果会暴露成裂图，便于发现文件缺失。
 */
export function resolveAssetRefs(md: string, resolve: (name: string) => string | null): string {
  if (!md) return md
  const dir = NOTE_ASSET_DIR
  const imageRe = new RegExp(`!\\[([^\\]]*)\\]\\((?:<${dir}/([^>]+)>|${dir}/([^)\\s]+))\\)`, 'g')
  const linkRe = new RegExp(`(?<!!)\\[([^\\]]*)\\]\\((?:<${dir}/([^>]+)>|${dir}/([^)\\s]+))\\)`, 'g')
  const replaced = md.replace(imageRe, (match, alt: string, angled: string, plain: string) => {
    const url = resolve(angled || plain)
    return url ? `![${alt}](${url})` : match
  })
  return replaced.replace(linkRe, (match, text: string, angled: string, plain: string) => {
    const url = resolve(angled || plain)
    return url ? `[${text}](${url})` : match
  })
}

const renderer = new marked.Renderer()

const renderLink = renderer.link.bind(renderer)
renderer.link = function (this: any, token: any) {
  const href: string = token.href ?? ''
  if (href.startsWith(POS_SCHEME)) {
    let coord = href.slice(POS_SCHEME.length)
    try {
      coord = decodeURIComponent(coord)
    } catch {
      // 编码异常时按原文使用
    }
    const label = this.parser.parseInline(token.tokens)
    return `<a class="${NOTE_POS_CLASS}" data-coord="${escapeAttr(coord)}">${label}</a>`
  }
  return renderLink(token).replace('<a ', '<a target="_blank" rel="noopener noreferrer" ')
}

renderer.code = function ({ text, lang }: { text: string; lang?: string }) {
  const language = lang && hljs.getLanguage(lang) ? lang : 'plaintext'
  const highlighted = hljs.highlight(text, { language }).value
  return `<pre><code class="hljs language-${language}">${highlighted}</code></pre>`
}

marked.setOptions({ gfm: true, breaks: true, renderer })

DOMPurify.addHook('afterSanitizeAttributes', (node) => {
  if (node.tagName === 'A' && node.hasAttribute('href')) {
    node.setAttribute('target', '_blank')
    node.setAttribute('rel', 'noopener noreferrer')
  }
})

export function renderMarkdown(text: string): string {
  if (!text) return ''
  return DOMPurify.sanitize(marked.parse(text) as string)
}

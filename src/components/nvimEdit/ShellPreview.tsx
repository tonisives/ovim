const escaped = /\\[\s\S]/
const variable = /\$(?:\{\w+\}|\w+|[?@*#$!-])/
const interpolation = new RegExp(`(${escaped.source}|${variable.source})`, "g")
const tokens = new RegExp([
  escaped,
  /(?:^|[\s;|&()])#[^\n]*/,
  /'[^']*'|"(?:\\[\s\S]|[^"\\])*"/,
  variable,
  /[\w-]+/,
].map((pattern) => pattern.source).join("|"), "g")

const keywords = new Set([
  "if", "then", "elif", "else", "fi", "for", "in", "do", "done", "while", "until", "case", "esac",
  "function", "return", "exit", "exec", "set", "export", "local", "command", "echo", "printf",
  "source", "shift", "trap", "break", "continue",
])

function tokenKind(text: string, next: string) {
  if (text.startsWith("\\")) return
  if (text.startsWith("'") || text.startsWith('"')) return "string"
  if (text.startsWith("$") || (next === "=" && /^\w/.test(text))) return "variable"
  if (text.includes("#")) return "comment"
  if (keywords.has(text)) return "keyword"
}

function quotedText(text: string) {
  return text.split(interpolation).map((part, i) =>
    i % 2 && part.startsWith("$") ? <span className="variable" key={i}>{part}</span> : part
  )
}

// Keep the original source as text nodes, including any HTML in the script.
export function ShellPreview({ source }: { source: string }) {
  const parts = []
  let offset = 0
  for (const { 0: text, index = 0 } of source.matchAll(tokens)) {
    const end = index + text.length
    const kind = tokenKind(text, source[end])
    if (!kind) continue
    parts.push(source.slice(offset, index))
    parts.push(<span className={kind} key={index}>{text.startsWith('"') ? quotedText(text) : text}</span>)
    offset = end
  }
  parts.push(source.slice(offset))
  return <pre tabIndex={0}><code>{parts}</code></pre>
}

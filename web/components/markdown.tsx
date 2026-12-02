'use client'

import React from 'react'

function renderInline(text: string): React.ReactNode[] {
  const parts: React.ReactNode[] = []
  const regex = /(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\))/g
  let lastIndex = 0
  let match: RegExpExecArray | null

  while ((match = regex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      parts.push(text.slice(lastIndex, match.index))
    }
    const token = match[0]
    if (token.startsWith('`')) {
      parts.push(
        <code
          key={match.index}
          className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-[12px] text-zinc-900 dark:bg-zinc-800 dark:text-zinc-100"
        >
          {token.slice(1, -1)}
        </code>,
      )
    } else if (token.startsWith('**')) {
      parts.push(
        <strong key={match.index} className="font-semibold text-zinc-950 dark:text-zinc-50">
          {token.slice(2, -2)}
        </strong>,
      )
    } else if (token.startsWith('[')) {
      const m = token.match(/^\[([^\]]+)\]\(([^)]+)\)$/)
      if (m && /^https?:\/\//i.test(m[2])) {
        parts.push(
          <a
            key={match.index}
            href={m[2]}
            target="_blank"
            rel="noreferrer"
            className="underline decoration-zinc-400 underline-offset-4 hover:decoration-zinc-900 dark:hover:decoration-zinc-100"
          >
            {m[1]}
          </a>,
        )
      } else {
        parts.push(token)
      }
    }
    lastIndex = regex.lastIndex
  }
  if (lastIndex < text.length) {
    parts.push(text.slice(lastIndex))
  }
  return parts
}

export function Markdown({ content }: { content: string }) {
  if (!content.trim()) {
    return (
      <p className="text-sm text-zinc-500">
        No usage guide written yet. Admins or the draft owner can add one via Edit.
      </p>
    )
  }

  const lines = content.replace(/\r\n/g, '\n').split('\n')
  const blocks: React.ReactNode[] = []
  let i = 0

  while (i < lines.length) {
    const line = lines[i]

    if (line.trim().startsWith('```')) {
      const codeLines: string[] = []
      i++
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i])
        i++
      }
      i++
      blocks.push(
        <pre
          key={`code-${i}`}
          className="overflow-x-auto rounded-lg border border-zinc-200 bg-zinc-950 p-3 font-mono text-xs leading-relaxed text-zinc-100 dark:border-zinc-800"
        >
          <code>{codeLines.join('\n')}</code>
        </pre>,
      )
      continue
    }

    if (line.startsWith('### ')) {
      blocks.push(
        <h4 key={i} className="pt-2 text-sm font-semibold text-zinc-900 dark:text-zinc-100">
          {renderInline(line.slice(4))}
        </h4>,
      )
      i++
      continue
    }
    if (line.startsWith('## ')) {
      blocks.push(
        <h3 key={i} className="pt-3 text-xs font-semibold tracking-wider text-zinc-500 uppercase">
          {renderInline(line.slice(3))}
        </h3>,
      )
      i++
      continue
    }
    if (line.startsWith('# ')) {
      blocks.push(
        <h2 key={i} className="text-base font-semibold text-zinc-950 dark:text-zinc-50">
          {renderInline(line.slice(2))}
        </h2>,
      )
      i++
      continue
    }

    if (line.trim().startsWith('- ') || line.trim().startsWith('* ')) {
      const items: string[] = []
      while (
        i < lines.length &&
        (lines[i].trim().startsWith('- ') || lines[i].trim().startsWith('* '))
      ) {
        items.push(lines[i].trim().slice(2))
        i++
      }
      blocks.push(
        <ul key={`ul-${i}`} className="list-disc space-y-1.5 pl-5 text-sm text-zinc-700 dark:text-zinc-300">
          {items.map((item, idx) => (
            <li key={idx}>{renderInline(item)}</li>
          ))}
        </ul>,
      )
      continue
    }

    if (!line.trim()) {
      i++
      continue
    }

    blocks.push(
      <p key={i} className="text-sm leading-relaxed text-zinc-700 dark:text-zinc-300">
        {renderInline(line)}
      </p>,
    )
    i++
  }

  return <div className="space-y-2.5">{blocks}</div>
}

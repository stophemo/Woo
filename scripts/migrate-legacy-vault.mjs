#!/usr/bin/env node
/**
 * 把旧版 Woo SQLite 笔记合并导出为 Markdown 文件夹。
 *
 * 用法：
 *   node scripts/migrate-legacy-vault.mjs <目标目录> <db1> <db2> ...
 *
 * - 按笔记 id 去重，同一篇取 update_time 最新的一份。
 * - 保留 note_folder 的目录层级。
 * - 不修改原数据库；目标目录中已存在的同名文件会加后缀，不覆盖。
 */
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import TurndownService from 'turndown'
import { tables, strikethrough } from 'turndown-plugin-gfm'

const [, , targetArg, ...dbPaths] = process.argv
if (!targetArg || dbPaths.length === 0) {
  console.error('用法: node scripts/migrate-legacy-vault.mjs <目标目录> <db...>')
  process.exit(1)
}
const target = path.resolve(targetArg)

function query(db, sql) {
  const output = execFileSync('sqlite3', ['-json', db, sql], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 })
  return output.trim() ? JSON.parse(output) : []
}

const turndown = new TurndownService({
  headingStyle: 'atx',
  bulletListMarker: '-',
  codeBlockStyle: 'fenced',
  emDelimiter: '*',
  strongDelimiter: '**',
})
turndown.use([tables, strikethrough])
turndown.addRule('taskList', {
  filter: (node) =>
    node.nodeName === 'LI' &&
    (node.getAttribute('data-checked') !== null ||
      node.parentElement?.getAttribute('data-type') === 'taskList'),
  replacement: (content, node) => {
    const checked = node.getAttribute('data-checked') === 'true'
    return `- [${checked ? 'x' : ' '}] ${content.trim()}\n`
  },
})
turndown.addRule('emptyParagraph', {
  filter: (node) => node.nodeName === 'P' && !node.textContent?.trim() && !node.querySelector?.('img'),
  replacement: () => '',
})

function safeName(value, fallback = '未命名') {
  const name = String(value || '')
    .replace(/[\\/:*?"<>|]/g, '-')
    .replace(/[\u0000-\u001f]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
  return (name || fallback).slice(0, 100)
}

const folders = new Map()
const documents = new Map()
const sourceCounts = {}

for (const db of dbPaths) {
  const folderRows = query(db, 'SELECT id, parent_id, name, update_time FROM note_folder WHERE deleted = 0')
  const documentRows = query(db, 'SELECT id, folder_id, title, content, update_time FROM note_document WHERE deleted = 0')
  sourceCounts[db] = { folders: folderRows.length, documents: documentRows.length }
  for (const row of folderRows) {
    const previous = folders.get(row.id)
    if (!previous || String(row.update_time || '') >= String(previous.update_time || '')) folders.set(row.id, row)
  }
  for (const row of documentRows) {
    const previous = documents.get(row.id)
    if (!previous || String(row.update_time || '') >= String(previous.update_time || '')) documents.set(row.id, row)
  }
}

const folderPathCache = new Map()
const visiting = new Set()
function folderPath(id) {
  if (!id) return ''
  if (folderPathCache.has(id)) return folderPathCache.get(id)
  if (visiting.has(id)) return ''
  visiting.add(id)
  const folder = folders.get(id)
  if (!folder) {
    visiting.delete(id)
    return ''
  }
  const parent = folderPath(folder.parent_id)
  const result = [parent, safeName(folder.name)].filter(Boolean).join('/')
  visiting.delete(id)
  folderPathCache.set(id, result)
  return result
}

function markdown(html) {
  const source = String(html || '')
  if (!source.trim()) return ''
  try {
    return turndown.turndown(source).replace(/\n{3,}/g, '\n\n').trimEnd() + '\n'
  } catch (error) {
    console.warn('HTML 转换失败，按纯文本导出:', error?.message || error)
    return source.replace(/<[^>]+>/g, '').trim() + '\n'
  }
}

fs.mkdirSync(target, { recursive: true })
let written = 0
const usedPaths = new Set()

for (const document of [...documents.values()].sort((a, b) =>
  String(a.update_time || '').localeCompare(String(b.update_time || '')),
)) {
  const dir = path.join(target, ...folderPath(document.folder_id).split('/').filter(Boolean))
  fs.mkdirSync(dir, { recursive: true })
  const base = safeName(document.title)
  let file = path.join(dir, `${base}.md`)
  if (usedPaths.has(file) || fs.existsSync(file)) {
    file = path.join(dir, `${base}-${String(document.id).slice(0, 6)}.md`)
  }
  usedPaths.add(file)
  fs.writeFileSync(file, markdown(document.content), 'utf8')
  written += 1
}

console.log(JSON.stringify({
  target,
  uniqueDocuments: documents.size,
  uniqueFolders: folders.size,
  written,
  sources: sourceCounts,
}, null, 2))

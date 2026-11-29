<template>
  <div class="md-vault-view">
    <aside class="md-vault-sidebar">
      <div class="md-vault-sidebar-head">
        <div>
          <div class="md-vault-title">Markdown 文件库</div>
          <div class="md-vault-subtitle">本地文件是唯一事实源</div>
        </div>
        <button type="button" class="md-vault-icon-btn" title="关闭文件库" @click="close">
          ×
        </button>
      </div>

      <div v-if="root" class="md-vault-root" :title="root">{{ root }}</div>
      <button v-else type="button" class="md-vault-primary-btn" @click="chooseRoot">
        选择 Markdown 文件夹
      </button>

      <div v-if="root" class="md-vault-toolbar">
        <button type="button" :disabled="loading" @click="refreshNotes">
          {{ loading ? '索引中…' : '刷新' }}
        </button>
        <button type="button" :disabled="!activePath" @click="togglePreview">
          {{ preview ? '编辑' : '预览' }}
        </button>
        <button type="button" :disabled="!dirty || saving" @click="saveNow">保存</button>
        <button type="button" :disabled="syncing || !root" @click="syncNow">
          {{ syncing ? '同步中' : '同步' }}
        </button>
      </div>

      <div class="md-vault-tree-wrap">
        <MarkdownFileTree
          v-if="tree.length"
          :nodes="tree"
          :active-path="activePath"
          :expanded="expanded"
          @select="openNote"
          @toggle="toggleFolder"
        />
        <div v-else class="md-vault-empty-small">
          {{ root ? '没有 Markdown 文件' : '选择文件夹后开始' }}
        </div>
      </div>

      <div class="md-vault-sidebar-footer">
        <span>{{ notes.length }} 个文件</span>
        <span v-if="watching" class="md-vault-watch-dot">监听中</span>
      </div>
    </aside>

    <main class="md-vault-main">
      <header class="md-vault-header">
        <div class="md-vault-header-path" :title="activePath">
          {{ activePath || '未打开文件' }}
        </div>
        <div class="md-vault-header-meta">
          <span v-if="status" class="md-vault-status">{{ status }}</span>
          <span v-if="externalChanged" class="md-vault-warning">外部已修改</span>
          <button type="button" class="md-vault-small-btn" @click="createNote">新建</button>
          <button type="button" class="md-vault-small-btn" :disabled="!activePath" @click="renameNote">
            重命名
          </button>
          <button type="button" class="md-vault-small-btn danger" :disabled="!activePath" @click="trashNote">
            删除
          </button>
        </div>
      </header>

      <div v-if="!root" class="md-vault-empty">
        <div class="md-vault-empty-title">选择一个本地 Markdown 文件夹</div>
        <p>Woo 会直接读写其中的 <code>.md</code> / <code>.txt</code>，不导入数据库。</p>
        <button type="button" class="md-vault-primary-btn" @click="chooseRoot">
          选择文件夹
        </button>
      </div>

      <div v-else-if="!activePath" class="md-vault-empty">
        <div class="md-vault-empty-title">从左侧打开一篇笔记</div>
        <p>修改后自动保存，也可以按 <kbd>⌘</kbd> / <kbd>Ctrl</kbd> + <kbd>S</kbd> 立即保存。</p>
      </div>

      <template v-else>
        <div v-show="!preview" ref="editorHost" class="md-vault-editor"></div>
        <iframe
          v-if="preview"
          class="md-vault-preview"
          :srcdoc="previewDoc"
          sandbox=""
          referrerpolicy="no-referrer"
        ></iframe>
      </template>
    </main>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import { basicSetup } from 'codemirror'
import { markdown } from '@codemirror/lang-markdown'
import { EditorView, keymap } from '@codemirror/view'
import { marked } from 'marked'
import { invoke } from '../../services/api'
import MarkdownFileTree from './MarkdownFileTree.vue'
import type { MarkdownNoteSummary, MarkdownTreeNode } from '../../types/markdownVault'

const ROOT_KEY = 'woo.markdownVault.root'
const SAVE_DELAY = 800
const EXTERNAL_CHECK_DELAY = 5000

const emit = defineEmits<{
  close: []
}>()

const root = ref(localStorage.getItem(ROOT_KEY) || '')
const notes = ref<MarkdownNoteSummary[]>([])
const activePath = ref('')
const expanded = ref<Set<string>>(new Set())
const editorContent = ref('')
const savedContent = ref('')
const loadedHash = ref('')
const status = ref('')
const externalChanged = ref(false)
const loading = ref(false)
const saving = ref(false)
const syncing = ref(false)
const preview = ref(false)
const watching = ref(false)
const editorHost = ref<HTMLElement | null>(null)

let view: EditorView | null = null
let saveTimer: number | null = null
let externalTimer: number | null = null
let suppressEditorUpdate = false

const dirty = computed(() => editorContent.value !== savedContent.value)

const tree = computed(() => buildTree(notes.value))

const previewDoc = computed(() => {
  const body = marked.parse(editorContent.value || '', {
    gfm: true,
    breaks: true,
  }) as string
  return `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<style>
  :root { color-scheme: light dark; }
  body {
    margin: 0;
    padding: 32px 40px 80px;
    color: #24353d;
    background: #fbfcfc;
    font: 16px/1.75 "Woo Sans", -apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif;
  }
  h1, h2, h3, h4, h5, h6 { line-height: 1.35; margin: 1.5em 0 0.6em; }
  h1 { font-size: 1.9em; } h2 { font-size: 1.55em; } h3 { font-size: 1.28em; }
  p, ul, ol, blockquote, pre, table { margin: 0.8em 0; }
  a { color: #337c9a; }
  code { background: #edf3f4; padding: 0.15em 0.35em; border-radius: 4px; font-size: 0.9em; }
  pre { background: #f1f5f6; border: 1px solid #dbe6e9; border-radius: 8px; padding: 14px 16px; overflow: auto; }
  pre code { background: transparent; padding: 0; }
  blockquote { border-left: 3px solid #bdd1d7; margin-left: 0; padding-left: 14px; color: #5d7078; }
  table { border-collapse: collapse; width: 100%; }
  th, td { border: 1px solid #dbe6e9; padding: 7px 10px; text-align: left; }
  th { background: #eef3f4; }
  img { max-width: 100%; }
  hr { border: 0; border-top: 1px solid #dbe6e9; margin: 2em 0; }
  input[type="checkbox"] { margin-right: 0.4em; }
  @media (prefers-color-scheme: dark) {
    body { color: #d8e2e6; background: #1e2426; }
    a { color: #7cc4dd; }
    code { background: #2a3336; }
    pre { background: #242c2f; border-color: #394447; }
    blockquote { border-color: #4b5c61; color: #a8b7bc; }
    th, td { border-color: #394447; }
    th { background: #2a3336; }
    hr { border-color: #394447; }
  }
</style>
</head>
<body>${body}</body>
</html>`
})

function editorText(): string {
  return view?.state.doc.toString() ?? editorContent.value
}

function initEditor() {
  if (view && !view.dom.isConnected) {
    view.destroy()
    view = null
  }
  if (!editorHost.value || view) return
  view = new EditorView({
    doc: '',
    parent: editorHost.value,
    extensions: [
      basicSetup,
      markdown(),
      EditorView.lineWrapping,
      keymap.of([
        {
          key: 'Mod-s',
          run: () => {
            void saveNow()
            return true
          },
        },
      ]),
      EditorView.theme({
        '&': {
          height: '100%',
          backgroundColor: 'var(--editor-bg)',
          color: 'var(--editor-text)',
        },
        '.cm-scroller': {
          fontFamily: "'SFMono-Regular', Consolas, 'Liberation Mono', monospace",
          lineHeight: '1.75',
          overflow: 'auto',
        },
        '.cm-content': {
          padding: '28px 10px 96px',
          caretColor: 'var(--editor-caret)',
        },
        '.cm-gutters': {
          backgroundColor: 'var(--bg-secondary)',
          color: 'var(--text-muted)',
          border: 'none',
        },
        '.cm-activeLine': { backgroundColor: 'var(--bg-hover)' },
        '.cm-activeLineGutter': { backgroundColor: 'var(--bg-hover)' },
        '&.cm-focused': { outline: 'none' },
        '.cm-selectionBackground, ::selection': {
          backgroundColor: 'var(--editor-selection) !important',
        },
        '.cm-cursor': { borderLeftColor: 'var(--editor-caret)' },
      }),
      EditorView.updateListener.of((update) => {
        if (!update.docChanged || suppressEditorUpdate) return
        editorContent.value = update.state.doc.toString()
        externalChanged.value = false
        status.value = '未保存'
        scheduleSave()
      }),
    ],
  })
}

function setEditorText(content: string) {
  editorContent.value = content
  if (!view) return
  suppressEditorUpdate = true
  view.dispatch({
    changes: {
      from: 0,
      to: view.state.doc.length,
      insert: content,
    },
  })
  suppressEditorUpdate = false
}

function scheduleSave() {
  if (saveTimer) window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => {
    void saveNow()
  }, SAVE_DELAY)
}

async function saveNow() {
  if (!root.value || !activePath.value || saving.value) return
  if (!dirty.value) {
    status.value = '已保存'
    return
  }
  if (saveTimer) {
    window.clearTimeout(saveTimer)
    saveTimer = null
  }

  const path = activePath.value
  const content = editorText()
  saving.value = true
  status.value = '保存中…'
  try {
    const saved = await invoke<{
      note: MarkdownNoteSummary
      oldHash: string | null
      newHash: string
      blockCount: number
      changes: number
    }>('markdownVaultSave', {
      root: root.value,
      notePath: path,
      content,
    })
    if (activePath.value === path) {
      savedContent.value = content
      loadedHash.value = saved.note.contentHash
      status.value = saved.changes > 0 ? `已保存 · ${saved.changes} 处变化` : '已保存'
    }
    const index = notes.value.findIndex((note) => note.path === path)
    if (index >= 0) notes.value[index] = saved.note
  } catch (error: any) {
    status.value = error?.message || '保存失败'
  } finally {
    saving.value = false
  }
}

async function createNote() {
  if (!root.value) return
  const input = window.prompt('新文件名', '未命名.md')
  if (!input) return
  let path = input.trim().replace(/^[/\\]+/, '')
  if (!path) return
  if (!/\.(md|markdown|mdown|mkd|txt)$/i.test(path)) path += '.md'
  try {
    await invoke('markdownVaultCreate', {
      root: root.value,
      notePath: path,
      content: '',
    })
    await refreshNotes()
    await openNote(path)
    status.value = '已新建'
  } catch (error: any) {
    status.value = error?.message || '新建失败'
  }
}

async function renameNote() {
  if (!root.value || !activePath.value) return
  const oldPath = activePath.value
  const currentName = oldPath.split('/').pop() || oldPath
  const input = window.prompt('重命名', currentName)
  if (!input) return
  const name = input.trim().replace(/[/\\]/g, '-')
  if (!name || name === currentName) return
  const slash = oldPath.lastIndexOf('/')
  const target = slash >= 0 ? `${oldPath.slice(0, slash + 1)}${name}` : name
  if (dirty.value) await saveNow()
  if (dirty.value) return
  try {
    await invoke('markdownVaultRename', {
      root: root.value,
      fromPath: oldPath,
      toPath: target,
    })
    activePath.value = target
    await refreshNotes()
    loadedHash.value = notes.value.find((note) => note.path === target)?.contentHash || loadedHash.value
    status.value = '已重命名'
  } catch (error: any) {
    status.value = error?.message || '重命名失败'
  }
}

async function trashNote() {
  if (!root.value || !activePath.value) return
  if (!window.confirm(`把“${activePath.value}”移入 Woo 回收站？`)) return
  if (saveTimer) {
    window.clearTimeout(saveTimer)
    saveTimer = null
  }
  try {
    await invoke('markdownVaultTrash', {
      root: root.value,
      notePath: activePath.value,
    })
    activePath.value = ''
    setEditorText('')
    savedContent.value = ''
    loadedHash.value = ''
    await refreshNotes()
    status.value = '已移入回收站'
  } catch (error: any) {
    status.value = error?.message || '删除失败'
  }
}

async function syncNow() {
  if (!root.value || syncing.value) return
  syncing.value = true
  status.value = '同步中…'
  try {
    const summary = await invoke<{
      uploaded: number
      pulled: number
      applied: number
      conflicts: number
      skipped: number
    }>('markdownVaultSyncNow', { root: root.value })
    status.value = `同步完成 · 上传 ${summary.uploaded} · 拉取 ${summary.pulled} · 应用 ${summary.applied}`
    if (summary.conflicts > 0) status.value += ` · 冲突 ${summary.conflicts}`
    await refreshNotes()
  } catch (error: any) {
    status.value = error?.message || '同步失败'
  } finally {
    syncing.value = false
  }
}

async function openNote(path: string) {
  if (activePath.value === path && !dirty.value) return
  if (dirty.value && !window.confirm('当前文件有未保存的修改，切换会丢失。继续？')) return

  activePath.value = path
  status.value = '打开中…'
  externalChanged.value = false
  await nextTick()
  initEditor()
  try {
    const content = await invoke<string>('markdownVaultRead', {
      root: root.value,
      notePath: path,
    })
    setEditorText(content)
    savedContent.value = content
    loadedHash.value = notes.value.find((note) => note.path === path)?.contentHash || ''
    status.value = '已打开'
  } catch (error: any) {
    status.value = error?.message || '读取失败'
  }
}

async function refreshNotes() {
  if (!root.value || loading.value) return
  loading.value = true
  status.value = '索引中…'
  try {
    const summary = await invoke<{
      files: number
      blocks: number
      changed: number
      removed: number
      skipped: number
    }>('markdownVaultScan', { root: root.value })
    const list = await invoke<MarkdownNoteSummary[]>('markdownVaultList')
    notes.value = list
    status.value = `已索引 ${summary.files} 个文件 · ${summary.blocks} 个块`
    if (!expanded.value.size) expandAll(tree.value)
    if (activePath.value && !list.some((note) => note.path === activePath.value)) {
      activePath.value = ''
      setEditorText('')
      savedContent.value = ''
      loadedHash.value = ''
    }
  } catch (error: any) {
    status.value = error?.message || '索引失败'
  } finally {
    loading.value = false
  }
}

async function chooseRoot() {
  const picked = await open({
    directory: true,
    multiple: false,
    title: '选择 Markdown 文件夹',
  })
  if (typeof picked !== 'string') return

  root.value = picked
  localStorage.setItem(ROOT_KEY, picked)
  activePath.value = ''
  notes.value = []
  expanded.value = new Set()
  setEditorText('')
  savedContent.value = ''
  loadedHash.value = ''
  await refreshNotes()
  await startWatch()
}

async function startWatch() {
  if (!root.value) return
  try {
    await invoke('markdownVaultWatchStart', { root: root.value })
    watching.value = true
  } catch {
    watching.value = false
  }
}

function toggleFolder(path: string) {
  const next = new Set(expanded.value)
  if (next.has(path)) next.delete(path)
  else next.add(path)
  expanded.value = next
}

function expandAll(nodes: MarkdownTreeNode[]) {
  const next = new Set<string>()
  const walk = (items: MarkdownTreeNode[]) => {
    for (const item of items) {
      if (item.kind === 'folder') {
        next.add(item.path)
        walk(item.children || [])
      }
    }
  }
  walk(nodes)
  expanded.value = next
}

function buildTree(items: MarkdownNoteSummary[]): MarkdownTreeNode[] {
  const rootNode: MarkdownTreeNode = {
    name: '',
    path: '',
    kind: 'folder',
    children: [],
  }
  const folders = new Map<string, MarkdownTreeNode>([['', rootNode]])

  for (const item of items) {
    const parts = item.path.split('/').filter(Boolean)
    if (!parts.length) continue
    let parent = rootNode
    let current = ''
    for (let index = 0; index < parts.length; index += 1) {
      const part = parts[index]
      current = current ? `${current}/${part}` : part
      const isFile = index === parts.length - 1
      if (isFile) {
        parent.children!.push({
          name: part,
          path: item.path,
          kind: 'file',
        })
      } else {
        let folder = folders.get(current)
        if (!folder) {
          folder = {
            name: part,
            path: current,
            kind: 'folder',
            children: [],
          }
          folders.set(current, folder)
          parent.children!.push(folder)
        }
        parent = folder
      }
    }
  }

  const sort = (nodes: MarkdownTreeNode[]) => {
    nodes.sort((left, right) => {
      if (left.kind !== right.kind) return left.kind === 'folder' ? -1 : 1
      return left.name.localeCompare(right.name, 'zh-Hans-CN')
    })
    for (const node of nodes) {
      if (node.children) sort(node.children)
    }
  }
  sort(rootNode.children || [])
  return rootNode.children || []
}

async function checkExternalChange() {
  if (!root.value || !activePath.value || !view || saving.value) return
  if (dirty.value) return

  const path = activePath.value
  try {
    const list = await invoke<MarkdownNoteSummary[]>('markdownVaultList')
    notes.value = list
    const note = list.find((item) => item.path === path)
    if (!note) {
      activePath.value = ''
      setEditorText('')
      savedContent.value = ''
      loadedHash.value = ''
      status.value = '文件已在外部删除'
      return
    }
    if (note.contentHash === loadedHash.value) return

    const content = await invoke<string>('markdownVaultRead', {
      root: root.value,
      notePath: path,
    })
    if (dirty.value || activePath.value !== path) {
      externalChanged.value = true
      status.value = '外部文件已变化，当前有未保存内容'
      return
    }
    setEditorText(content)
    savedContent.value = content
    loadedHash.value = note.contentHash
    status.value = '已从磁盘重新加载'
  } catch {
    // 轮询失败不打断编辑，下一次继续。
  }
}

function togglePreview() {
  preview.value = !preview.value
  if (!preview.value) {
    window.setTimeout(() => view?.requestMeasure(), 0)
  }
}

function close() {
  if (dirty.value && !window.confirm('当前文件有未保存的修改，关闭会丢失。继续？')) return
  emit('close')
}

onMounted(async () => {
  initEditor()
  if (root.value) {
    await refreshNotes()
    await startWatch()
  }
  externalTimer = window.setInterval(() => {
    void checkExternalChange()
  }, EXTERNAL_CHECK_DELAY)
})

onBeforeUnmount(() => {
  if (saveTimer) window.clearTimeout(saveTimer)
  if (externalTimer) window.clearInterval(externalTimer)
  if (dirty.value) void saveNow()
  view?.destroy()
  view = null
})
</script>

<style scoped>
.md-vault-view {
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  background: var(--bg-primary);
  color: var(--text-primary);
}

.md-vault-sidebar {
  display: flex;
  flex-direction: column;
  width: 286px;
  min-width: 220px;
  border-right: 1px solid var(--border-primary);
  background: var(--bg-secondary);
}

.md-vault-sidebar-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 16px 14px 10px;
}

.md-vault-title {
  font-size: 14px;
  font-weight: 700;
}

.md-vault-subtitle {
  margin-top: 3px;
  color: var(--text-muted);
  font-size: 11px;
}

.md-vault-icon-btn {
  width: 26px;
  height: 26px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-secondary);
  cursor: pointer;
  font-size: 20px;
  line-height: 1;
}

.md-vault-icon-btn:hover {
  background: var(--bg-hover);
}

.md-vault-root {
  margin: 0 14px 10px;
  overflow: hidden;
  color: var(--text-muted);
  font-family: var(--font-mono, monospace);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-vault-primary-btn {
  align-self: flex-start;
  margin: 0 14px 12px;
  padding: 8px 12px;
  border: 0;
  border-radius: 7px;
  background: var(--accent);
  color: #fff;
  cursor: pointer;
  font-size: 12px;
  font-weight: 600;
}

.md-vault-primary-btn:hover {
  background: var(--accent-hover);
}

.md-vault-toolbar {
  display: flex;
  gap: 6px;
  padding: 0 12px 10px;
}

.md-vault-toolbar button {
  flex: 1;
  padding: 5px 4px;
  border: 1px solid var(--border-primary);
  border-radius: 6px;
  background: var(--bg-surface);
  color: var(--text-secondary);
  cursor: pointer;
  font-size: 11px;
}

.md-vault-toolbar button:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.md-vault-toolbar button:disabled {
  cursor: default;
  opacity: 0.45;
}

.md-vault-tree-wrap {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 2px 6px 12px;
}

.md-vault-empty-small {
  padding: 18px 12px;
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.6;
}

.md-vault-sidebar-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 9px 14px;
  border-top: 1px solid var(--border-secondary);
  color: var(--text-muted);
  font-size: 11px;
}

.md-vault-watch-dot {
  color: var(--accent);
}

.md-vault-main {
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  flex-direction: column;
  background: var(--editor-bg);
}

.md-vault-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 44px;
  padding: 0 18px;
  border-bottom: 1px solid var(--border-secondary);
  background: var(--bg-surface);
}

.md-vault-header-path {
  overflow: hidden;
  color: var(--text-secondary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-vault-header-meta {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
  font-size: 11px;
}

.md-vault-status {
  color: var(--text-muted);
}

.md-vault-warning {
  color: #b26a00;
}

.md-vault-small-btn {
  padding: 4px 8px;
  border: 1px solid var(--border-primary);
  border-radius: 5px;
  background: var(--bg-surface);
  color: var(--text-secondary);
  cursor: pointer;
  font-size: 11px;
}

.md-vault-small-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.md-vault-small-btn.danger:hover:not(:disabled) {
  border-color: #d98b8b;
  color: #b33a3a;
}

.md-vault-small-btn:disabled {
  cursor: default;
  opacity: 0.45;
}

.md-vault-editor {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.md-vault-editor :deep(.cm-editor) {
  height: 100%;
}

.md-vault-preview {
  flex: 1;
  width: 100%;
  min-height: 0;
  border: 0;
  background: var(--editor-bg);
}

.md-vault-empty {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 32px;
  color: var(--text-muted);
  text-align: center;
}

.md-vault-empty-title {
  color: var(--text-secondary);
  font-size: 16px;
  font-weight: 600;
}

.md-vault-empty p {
  margin: 0;
  font-size: 12px;
  line-height: 1.7;
}

.md-vault-empty code,
.md-vault-empty kbd {
  padding: 1px 4px;
  border-radius: 4px;
  background: var(--bg-hover);
  color: var(--text-secondary);
  font-family: var(--font-mono, monospace);
  font-size: 11px;
}

@media (max-width: 768px) {
  .md-vault-sidebar {
    width: 42vw;
    min-width: 150px;
  }
}
</style>

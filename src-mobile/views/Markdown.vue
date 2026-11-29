<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { showConfirmDialog, showToast } from 'vant'
import { open } from '@tauri-apps/plugin-dialog'
import { basicSetup } from 'codemirror'
import { markdown } from '@codemirror/lang-markdown'
import { EditorView, keymap } from '@codemirror/view'
import { marked } from 'marked'
import { invoke } from '../../src/services/api'
import type { MarkdownNoteSummary } from '../../src/types/markdownVault'

const router = useRouter()
const ROOT_KEY = 'woo.markdownVault.root'
const SAVE_DELAY = 800

const root = ref(localStorage.getItem(ROOT_KEY) || '')
const notes = ref<MarkdownNoteSummary[]>([])
const activePath = ref('')
const editorContent = ref('')
const savedContent = ref('')
const status = ref('')
const loadedHash = ref('')
const loading = ref(false)
const saving = ref(false)
const syncing = ref(false)
const preview = ref(false)
const permissionGranted = ref(true)
const permissionChecked = ref(false)
const editorHost = ref<HTMLElement | null>(null)
const showNewDialog = ref(false)
const newName = ref('未命名.md')

let view: EditorView | null = null
let saveTimer: number | null = null
let externalTimer: number | null = null
let suppressEditorUpdate = false

const dirty = computed(() => editorContent.value !== savedContent.value)
const title = computed(() => (activePath.value ? activePath.value.split('/').pop() || activePath.value : 'Markdown 文件库'))
const needPermission = computed(() => !permissionGranted.value)

const previewDoc = computed(() => {
  const body = marked.parse(editorContent.value || '', { gfm: true, breaks: true }) as string
  return `<!doctype html><html><head><meta charset="utf-8"><style>
    body{margin:0;padding:20px 18px 48px;color:#24353d;background:#fbfcfc;font:15px/1.75 -apple-system,BlinkMacSystemFont,"PingFang SC","Microsoft YaHei",sans-serif}
    h1,h2,h3{line-height:1.35;margin:1.2em 0 .5em}h1{font-size:1.7em}h2{font-size:1.4em}h3{font-size:1.2em}
    p,ul,ol,blockquote,pre,table{margin:.7em 0}a{color:#337c9a}
    code{background:#edf3f4;padding:.12em .3em;border-radius:4px;font-size:.9em}
    pre{background:#f1f5f6;border:1px solid #dbe6e9;border-radius:8px;padding:12px;overflow:auto}
    pre code{background:transparent;padding:0}
    blockquote{border-left:3px solid #bdd1d7;margin-left:0;padding-left:12px;color:#5d7078}
    table{border-collapse:collapse;width:100%}th,td{border:1px solid #dbe6e9;padding:6px 8px;text-align:left}th{background:#eef3f4}
    img{max-width:100%}hr{border:0;border-top:1px solid #dbe6e9;margin:2em 0}
  </style></head><body>${body}</body></html>`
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
      keymap.of([{ key: 'Mod-s', run: () => { void saveNow(); return true } }]),
      EditorView.theme({
        '&': { height: '100%', backgroundColor: 'var(--w-canvas)', color: 'var(--w-ink)' },
        '.cm-scroller': { fontFamily: "'SFMono-Regular', Consolas, monospace", lineHeight: '1.7' },
        '.cm-content': { padding: '16px 6px 120px', caretColor: 'var(--w-ink)' },
        '.cm-gutters': { backgroundColor: 'var(--w-paper)', color: 'var(--w-ink-3)', border: 'none' },
        '.cm-activeLine': { backgroundColor: 'var(--w-line-soft)' },
        '.cm-activeLineGutter': { backgroundColor: 'var(--w-line-soft)' },
        '&.cm-focused': { outline: 'none' },
        '.cm-selectionBackground, ::selection': { backgroundColor: 'rgba(61,138,168,.22) !important' },
      }),
      EditorView.updateListener.of(update => {
        if (!update.docChanged || suppressEditorUpdate) return
        editorContent.value = update.state.doc.toString()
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
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: content } })
  suppressEditorUpdate = false
}

function scheduleSave() {
  if (saveTimer) window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => { void saveNow() }, SAVE_DELAY)
}

async function saveNow() {
  if (!root.value || !activePath.value || saving.value || !dirty.value) return
  if (saveTimer) {
    window.clearTimeout(saveTimer)
    saveTimer = null
  }
  const path = activePath.value
  const content = editorText()
  saving.value = true
  status.value = '保存中'
  try {
    const saved = await invoke<{ note: MarkdownNoteSummary }>('markdownVaultSave', {
      root: root.value,
      notePath: path,
      content,
    })
    if (activePath.value === path) {
      savedContent.value = content
      loadedHash.value = saved.note.contentHash
      status.value = '已保存'
    }
    const index = notes.value.findIndex(note => note.path === path)
    if (index >= 0) notes.value[index] = saved.note
  } catch (error: any) {
    status.value = error?.message || '保存失败'
    showToast(status.value)
  } finally {
    saving.value = false
  }
}

async function loadNotes() {
  if (!root.value || loading.value) return
  loading.value = true
  status.value = '索引中'
  try {
    await invoke('markdownVaultScan', { root: root.value })
    notes.value = await invoke<MarkdownNoteSummary[]>('markdownVaultList')
    status.value = `${notes.value.length} 个文件`
  } catch (error: any) {
    status.value = error?.message || '索引失败'
    showToast(status.value)
  } finally {
    loading.value = false
  }
}

async function checkPermission() {
  try {
    const result = await invoke<{ granted: boolean }>('androidStorageStatus')
    permissionGranted.value = result.granted
  } catch {
    permissionGranted.value = true
  } finally {
    permissionChecked.value = true
  }
}

async function requestPermission() {
  try {
    const result = await invoke<{ granted: boolean }>('androidStorageRequest')
    permissionGranted.value = result.granted
    if (!result.granted) showToast('还没有获得“所有文件访问”权限')
    else await loadNotes()
  } catch (error: any) {
    showToast(error?.message || '无法打开权限设置')
  }
}

async function pickFolder() {
  try {
    const result = await invoke<{ path: string }>('androidStoragePickFolder', { currentPath: root.value })
    root.value = result.path
    localStorage.setItem(ROOT_KEY, result.path)
    activePath.value = ''
    notes.value = []
    await loadNotes()
    await startWatch()
  } catch (error: any) {
    // 非 Android 或原生选择器不可用时，退回 Tauri 对话框。
    try {
      const picked = await open({ directory: true, multiple: false, title: '选择 Markdown 文件夹' })
      if (typeof picked === 'string') {
        root.value = picked
        localStorage.setItem(ROOT_KEY, picked)
        activePath.value = ''
        notes.value = []
        await loadNotes()
        await startWatch()
      }
    } catch {
      showToast(error?.message || '选择文件夹失败')
    }
  }
}

async function startWatch() {
  if (!root.value) return
  try {
    await invoke('markdownVaultWatchStart', { root: root.value })
  } catch {
    // 监听失败不阻塞编辑。
  }
}

async function openNote(path: string) {
  if (dirty.value) {
    try {
      await showConfirmDialog({ title: '未保存', message: '当前文件有未保存内容，切换会丢失。' })
    } catch {
      return
    }
  }
  activePath.value = path
  preview.value = false
  status.value = '打开中'
  await nextTick()
  initEditor()
  try {
    const content = await invoke<string>('markdownVaultRead', { root: root.value, notePath: path })
    setEditorText(content)
    savedContent.value = content
    loadedHash.value = notes.value.find(note => note.path === path)?.contentHash || ''
    status.value = '已打开'
  } catch (error: any) {
    status.value = error?.message || '读取失败'
    showToast(status.value)
  }
}

async function closeNote() {
  if (dirty.value) {
    try {
      await showConfirmDialog({ title: '未保存', message: '当前文件有未保存内容，返回会丢失。' })
    } catch {
      return
    }
  }
  if (saveTimer) {
    window.clearTimeout(saveTimer)
    saveTimer = null
  }
  activePath.value = ''
  setEditorText('')
  savedContent.value = ''
  await loadNotes()
}

function openNewDialog() {
  if (!root.value) return
  newName.value = '未命名.md'
  showNewDialog.value = true
}

async function confirmCreate() {
  if (!root.value) return
  let path = newName.value.trim().replace(/^[/\\]+/, '')
  if (!path) return
  if (!/\.(md|markdown|mdown|mkd|txt)$/i.test(path)) path += '.md'
  try {
    await invoke('markdownVaultCreate', { root: root.value, notePath: path, content: '' })
    showNewDialog.value = false
    await loadNotes()
    await openNote(path)
  } catch (error: any) {
    showToast(error?.message || '新建失败')
  }
}

async function syncNow() {
  if (!root.value || syncing.value) return
  syncing.value = true
  status.value = '同步中'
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
    await loadNotes()
  } catch (error: any) {
    status.value = error?.message || '同步失败'
    showToast(status.value)
  } finally {
    syncing.value = false
  }
}

async function checkExternal() {
  if (!root.value || !activePath.value || saving.value) return
  const path = activePath.value
  try {
    const list = await invoke<MarkdownNoteSummary[]>('markdownVaultList')
    notes.value = list
    const note = list.find(item => item.path === path)
    if (!note) {
      activePath.value = ''
      setEditorText('')
      savedContent.value = ''
      loadedHash.value = ''
      status.value = '文件已在外部删除'
      return
    }
    if (note.contentHash === loadedHash.value) return
    const content = await invoke<string>('markdownVaultRead', { root: root.value, notePath: path })
    if (dirty.value || activePath.value !== path) {
      status.value = '外部已修改，当前有未保存内容'
      return
    }
    setEditorText(content)
    savedContent.value = content
    loadedHash.value = note.contentHash
    status.value = '已从磁盘重新加载'
  } catch {
    // 下一轮继续。
  }
}

function togglePreview() {
  preview.value = !preview.value
  if (!preview.value) window.setTimeout(() => view?.requestMeasure(), 0)
}

function goBack() {
  if (activePath.value) {
    void closeNote()
  } else if (window.history.length > 1) {
    router.back()
  } else {
    router.replace('/settings')
  }
}

function onVisibilityChange() {
  if (document.visibilityState === 'visible') void checkPermission()
}

onMounted(async () => {
  document.addEventListener('visibilitychange', onVisibilityChange)
  await checkPermission()
  if (root.value && permissionGranted.value) {
    await loadNotes()
    await startWatch()
  }
  externalTimer = window.setInterval(() => { void checkExternal() }, 5000)
})

onBeforeUnmount(() => {
  document.removeEventListener('visibilitychange', onVisibilityChange)
  if (saveTimer) window.clearTimeout(saveTimer)
  if (externalTimer) window.clearInterval(externalTimer)
  if (dirty.value) void saveNow()
  view?.destroy()
  view = null
})
</script>

<template>
  <div class="md-mobile-page">
    <van-nav-bar :title="title" left-arrow @click-left="goBack">
      <template #right>
        <span v-if="activePath" class="md-nav-action" @click="saveNow">保存</span>
      </template>
    </van-nav-bar>

    <template v-if="!activePath">
      <van-cell-group v-if="permissionChecked && needPermission" inset title="设备存储">
        <van-cell title="需要“所有文件访问”" label="与 Obsidian 一样，直接读写共享目录中的 Markdown 文件。" />
        <div class="md-permission-actions">
          <van-button type="primary" size="small" @click="requestPermission">去授权</van-button>
        </div>
      </van-cell-group>

      <div v-else class="md-root-bar">
        <van-field v-model="root" placeholder="选择或粘贴文件夹路径" :border="false" />
        <van-button size="small" type="primary" @click="pickFolder">选择</van-button>
      </div>

      <div v-if="root" class="md-mobile-toolbar">
        <van-button size="mini" plain :loading="loading" @click="loadNotes">刷新</van-button>
        <van-button size="mini" plain @click="openNewDialog">新建</van-button>
        <van-button size="mini" plain :loading="syncing" @click="syncNow">同步</van-button>
        <span class="md-mobile-status">{{ status }}</span>
      </div>

      <van-cell-group v-if="notes.length" inset>
        <van-cell
          v-for="note in notes"
          :key="note.path"
          :title="note.path.split('/').pop()"
          :label="note.path.includes('/') ? note.path.slice(0, note.path.lastIndexOf('/')) : ''"
          is-link
          @click="openNote(note.path)"
        />
      </van-cell-group>
      <van-empty v-else-if="root && !loading" description="还没有 Markdown 文件" />

      <van-dialog
        v-model:show="showNewDialog"
        title="新建 Markdown"
        show-cancel-button
        @confirm="confirmCreate"
      >
        <van-field v-model="newName" label="文件名" placeholder="例如：今天的想法.md" />
      </van-dialog>
    </template>

    <template v-else>
      <div class="md-mobile-editor-head">
        <span class="md-mobile-path">{{ activePath }}</span>
        <span class="md-mobile-status">{{ status }}</span>
        <button type="button" class="md-mobile-toggle" @click="togglePreview">
          {{ preview ? '编辑' : '预览' }}
        </button>
      </div>
      <div v-show="!preview" ref="editorHost" class="md-mobile-editor"></div>
      <iframe v-if="preview" class="md-mobile-preview" :srcdoc="previewDoc" sandbox="" referrerpolicy="no-referrer"></iframe>
    </template>
  </div>
</template>

<style scoped>
.md-mobile-page {
  min-height: 100vh;
  min-height: 100dvh;
  background: var(--w-paper);
}

.md-nav-action {
  color: var(--van-primary-color);
  font-size: 14px;
}

.md-permission-actions {
  padding: 0 16px 14px;
}

.md-root-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 12px 16px;
  padding: 4px 6px 4px 0;
  border: 1px solid var(--w-line);
  border-radius: 10px;
  background: var(--w-canvas);
}

.md-mobile-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 16px 10px;
}

.md-mobile-status {
  overflow: hidden;
  color: var(--w-ink-3);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-mobile-editor-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 14px;
  border-bottom: 1px solid var(--w-line);
  background: var(--w-canvas);
}

.md-mobile-path {
  flex: 1;
  overflow: hidden;
  color: var(--w-ink-2);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-mobile-toggle {
  border: 0;
  background: transparent;
  color: var(--van-primary-color);
  font-size: 13px;
}

.md-mobile-editor {
  height: calc(100dvh - 46px - 45px);
  overflow: hidden;
}

.md-mobile-editor :deep(.cm-editor) {
  height: 100%;
}

.md-mobile-preview {
  width: 100%;
  height: calc(100dvh - 46px - 45px);
  border: 0;
  background: var(--w-canvas);
}
</style>

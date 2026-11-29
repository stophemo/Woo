<template>
  <div class="md-vault-section">
    <h3>本地 Markdown</h3>
    <p class="md-vault-help">
      选择一个本地文件夹，Woo 会为其中的 <code>.md</code> / <code>.txt</code> 建立块索引。
      选择后可从左侧「Markdown 文件库」直接打开编辑；同步使用上面的同步空间账号和密钥。
    </p>

    <div class="md-vault-box">
      <div class="md-vault-row">
        <span class="md-vault-label">文件夹</span>
        <code class="md-vault-path">{{ root || '尚未选择' }}</code>
      </div>
      <div class="md-vault-actions">
        <button class="md-vault-btn" :disabled="busy" @click="pickRoot">选择文件夹</button>
        <button class="md-vault-btn primary" :disabled="busy || !root" @click="scan">
          {{ busy ? '处理中…' : '扫描索引' }}
        </button>
        <button class="md-vault-btn" :disabled="busy || !root" @click="toggleWatch">
          {{ watching ? '停止监听' : '开始监听' }}
        </button>
        <button class="md-vault-btn" :disabled="busy || !root" @click="syncNow">立即同步</button>
      </div>
      <p v-if="watching" class="md-vault-help">正在监听本地文件变化，每 3 秒检查一次。</p>
      <p v-if="notice" class="md-vault-notice">{{ notice }}</p>
      <p v-if="syncNotice" class="md-vault-notice">{{ syncNotice }}</p>
      <p v-if="error" class="md-vault-error">{{ error }}</p>
    </div>

    <div class="md-vault-box">
      <h4>迁移旧笔记</h4>
      <p class="md-vault-help">
        把当前数据库里的 HTML 笔记导出为 Markdown 文件。原数据库不会被修改。
      </p>
      <div class="md-vault-actions">
        <button class="md-vault-btn" :disabled="busy" @click="pickMigrateTarget">选择目标文件夹</button>
        <button class="md-vault-btn" :disabled="busy || !migrateTarget" @click="previewMigration">
          预览
        </button>
        <button
          class="md-vault-btn danger"
          :disabled="busy || !migrateTarget || !preview || preview.total === 0"
          @click="runMigration"
        >
          开始迁移
        </button>
      </div>
      <p v-if="migrateTarget" class="md-vault-path">目标：{{ migrateTarget }}</p>
      <div v-if="preview" class="md-vault-preview">
        <p>
          共 {{ preview.total }} 篇，可写入 {{ preview.willWrite }} 篇，冲突
          {{ preview.conflicts }} 篇，警告 {{ preview.warnings }} 条。
        </p>
        <ul>
          <li v-for="item in preview.items.slice(0, 8)" :key="item.path">
            {{ item.path }}
            <span v-if="item.warning" class="md-vault-warning">（{{ item.warning }}）</span>
          </li>
        </ul>
        <p v-if="preview.items.length > 8" class="md-vault-help">
          仅显示前 8 条，共 {{ preview.items.length }} 条。
        </p>
      </div>
      <p v-if="migrateNotice" class="md-vault-notice">{{ migrateNotice }}</p>
      <p v-if="migrateError" class="md-vault-error">{{ migrateError }}</p>
    </div>

    <div class="md-vault-box">
      <h4>设备配对</h4>
      <p class="md-vault-help">
        在旧设备生成一次性二维码（60 秒有效），新设备扫码或粘贴配对串即可加入。
        二维码包含同步密钥，等同于临时钥匙，请勿公开发送。
      </p>
      <div class="md-vault-actions">
        <button class="md-vault-btn" :disabled="busy" @click="createPairing">生成配对二维码</button>
        <button class="md-vault-btn" :disabled="busy" @click="showPairingInput = !showPairingInput">
          粘贴配对串
        </button>
      </div>
      <div v-if="pairingSvg" class="md-vault-qr" v-html="pairingSvg"></div>
      <div v-if="pairingPayload" class="md-vault-preview">
        <textarea v-model="pairingPayload" class="md-vault-textarea" rows="3" readonly></textarea>
        <div class="md-vault-actions">
          <button class="md-vault-btn" @click="copyPairing">复制配对串</button>
        </div>
      </div>
      <div v-if="showPairingInput" class="md-vault-preview">
        <textarea
          v-model="pairingInput"
          class="md-vault-textarea"
          rows="3"
          placeholder="粘贴 WOO-PAIR:2:..."
          spellcheck="false"
        ></textarea>
        <div class="md-vault-actions">
          <button class="md-vault-btn primary" :disabled="busy || !pairingInput.trim()" @click="importPairing">
            导入并加入空间
          </button>
        </div>
      </div>
      <p v-if="pairingNotice" class="md-vault-notice">{{ pairingNotice }}</p>
    </div>

    <div class="md-vault-box">
      <h4>恢复码</h4>
      <p class="md-vault-help">
        恢复码只在本地生成和保存，不会以明文上传云端。设备全部丢失时，用它从云端恢复。
        请存到密码管理器、U 盘或纸上，不要只放在这台设备。
      </p>
      <div class="md-vault-actions">
        <button class="md-vault-btn" :disabled="busy" @click="generateRecovery">生成恢复码</button>
        <button class="md-vault-btn" :disabled="busy" @click="showRecoveryInput = !showRecoveryInput">
          用恢复码恢复
        </button>
      </div>
      <div v-if="recoveryCode" class="md-vault-preview">
        <p>请把下面这串码保存到设备之外：</p>
        <code class="md-vault-path">{{ recoveryCode }}</code>
        <div class="md-vault-actions">
          <button class="md-vault-btn" @click="copyRecovery">复制恢复码</button>
        </div>
      </div>
      <div v-if="showRecoveryInput" class="md-vault-preview">
        <textarea
          v-model="recoveryInput"
          class="md-vault-textarea"
          rows="3"
          placeholder="粘贴恢复码"
          spellcheck="false"
        ></textarea>
        <div class="md-vault-actions">
          <button class="md-vault-btn primary" :disabled="busy || !recoveryInput.trim()" @click="restoreRecovery">
            恢复并加入空间
          </button>
        </div>
      </div>
      <p v-if="recoveryNotice" class="md-vault-notice">{{ recoveryNotice }}</p>
    </div>

    <div class="md-vault-box">
      <h4>快照</h4>
      <p class="md-vault-help">
        把当前文件夹打包成加密快照上传到云端；恢复时会把快照内容写回本地，冲突文件保留副本。
      </p>
      <div class="md-vault-actions">
        <button class="md-vault-btn" :disabled="busy || !root" @click="createSnapshot">创建快照</button>
        <button class="md-vault-btn danger" :disabled="busy || !root" @click="restoreSnapshot">从快照恢复</button>
      </div>
      <p v-if="snapshotNotice" class="md-vault-notice">{{ snapshotNotice }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import { invoke } from '../../services/api'

interface ScanSummary {
  root: string
  files: number
  blocks: number
  changed: number
  removed: number
  skipped: number
}

interface MigrateItem {
  title: string
  path: string
  status: string
  warning?: string | null
}

interface MigratePreview {
  total: number
  willWrite: number
  conflicts: number
  warnings: number
  items: MigrateItem[]
}

interface MigrateReport {
  written: number
  skipped: number
  failed: number
  errors: string[]
}

const ROOT_KEY = 'woo.markdownVault.root'
const root = ref(localStorage.getItem(ROOT_KEY) || '')
const migrateTarget = ref('')
const preview = ref<MigratePreview | null>(null)
const busy = ref(false)
const notice = ref('')
const error = ref('')
const migrateNotice = ref('')
const migrateError = ref('')
const watching = ref(false)
const syncNotice = ref('')
const recoveryCode = ref('')
const recoveryInput = ref('')
const showRecoveryInput = ref(false)
const recoveryNotice = ref('')
const snapshotNotice = ref('')
const pairingSvg = ref('')
const pairingPayload = ref('')
const pairingInput = ref('')
const showPairingInput = ref(false)
const pairingNotice = ref('')

async function pickRoot() {
  const picked = await open({ directory: true, multiple: false, title: '选择 Markdown 文件夹' })
  if (typeof picked === 'string') {
    root.value = picked
    localStorage.setItem(ROOT_KEY, picked)
    notice.value = ''
    error.value = ''
  }
}

async function refreshWatch() {
  try {
    const status = await invoke<{ running: boolean }>('markdown-vault-watch-status')
    watching.value = status.running
  } catch {
    watching.value = false
  }
}

async function toggleWatch() {
  if (!root.value || busy.value) return
  busy.value = true
  error.value = ''
  try {
    if (watching.value) {
      await invoke('markdown-vault-watch-stop')
      watching.value = false
    } else {
      await invoke('markdown-vault-watch-start', { root: root.value })
      watching.value = true
    }
  } catch (err: any) {
    error.value = err?.message || '切换监听失败'
  } finally {
    busy.value = false
  }
}

async function syncNow() {
  if (!root.value || busy.value) return
  busy.value = true
  syncNotice.value = ''
  error.value = ''
  try {
    const summary = await invoke<{
      uploaded: number
      pulled: number
      applied: number
      conflicts: number
      skipped: number
    }>('markdown-vault-sync-now', { root: root.value })
    syncNotice.value = `同步完成：上传 ${summary.uploaded}，拉取 ${summary.pulled}，应用 ${summary.applied}，冲突 ${summary.conflicts}。`
  } catch (err: any) {
    error.value = err?.message || '同步失败'
  } finally {
    busy.value = false
  }
}

onMounted(refreshWatch)

async function createPairing() {
  if (busy.value) return
  busy.value = true
  pairingNotice.value = ''
  error.value = ''
  try {
    const result = await invoke<{ payload: string; svg: string; expiresAt: number }>(
      'markdown-vault-pairing-create',
    )
    pairingPayload.value = result.payload
    pairingSvg.value = result.svg
    pairingNotice.value = '二维码 60 秒内有效，生成后请尽快扫码。'
  } catch (err: any) {
    error.value = err?.message || '生成配对二维码失败'
  } finally {
    busy.value = false
  }
}

async function copyPairing() {
  if (!pairingPayload.value) return
  try {
    await navigator.clipboard.writeText(pairingPayload.value)
    pairingNotice.value = '配对串已复制。'
  } catch {
    pairingNotice.value = '复制失败，请手动选择。'
  }
}

async function importPairing() {
  if (busy.value || !pairingInput.value.trim()) return
  busy.value = true
  pairingNotice.value = ''
  error.value = ''
  try {
    const result = await invoke<{ vaultId: string; deviceId: string }>(
      'markdown-vault-pairing-import',
      { payload: pairingInput.value.trim() },
    )
    pairingNotice.value = `已加入空间 ${result.vaultId}，设备 ${result.deviceId}。`
    pairingInput.value = ''
    showPairingInput.value = false
  } catch (err: any) {
    error.value = err?.message || '导入配对串失败'
  } finally {
    busy.value = false
  }
}

async function generateRecovery() {
  if (busy.value) return
  busy.value = true
  recoveryNotice.value = ''
  error.value = ''
  try {
    const result = await invoke<{ code: string; localPath: string; uploaded: boolean }>(
      'markdown-vault-recovery-generate',
    )
    recoveryCode.value = result.code
    recoveryNotice.value = result.uploaded
      ? '恢复码已生成，并已把加密恢复文件上传云端。'
      : '恢复码已生成，但上传云端失败；请检查同步空间配置。'
  } catch (err: any) {
    error.value = err?.message || '生成恢复码失败'
  } finally {
    busy.value = false
  }
}

async function copyRecovery() {
  if (!recoveryCode.value) return
  try {
    await navigator.clipboard.writeText(recoveryCode.value)
    recoveryNotice.value = '恢复码已复制，请存到设备之外。'
  } catch {
    recoveryNotice.value = '复制失败，请手动选择上面的恢复码。'
  }
}

async function restoreRecovery() {
  if (busy.value || !recoveryInput.value.trim()) return
  busy.value = true
  recoveryNotice.value = ''
  error.value = ''
  try {
    const result = await invoke<{ vaultId: string; deviceId: string }>(
      'markdown-vault-recovery-restore',
      { code: recoveryInput.value.trim() },
    )
    recoveryNotice.value = `已恢复到空间 ${result.vaultId}，设备 ${result.deviceId}。`
    recoveryInput.value = ''
    showRecoveryInput.value = false
  } catch (err: any) {
    error.value = err?.message || '恢复失败'
  } finally {
    busy.value = false
  }
}

async function createSnapshot() {
  if (!root.value || busy.value) return
  busy.value = true
  snapshotNotice.value = ''
  error.value = ''
  try {
    const count = await invoke<number>('markdown-vault-snapshot-create', { root: root.value })
    snapshotNotice.value = `快照已创建，共 ${count} 个文件。`
  } catch (err: any) {
    error.value = err?.message || '创建快照失败'
  } finally {
    busy.value = false
  }
}

async function restoreSnapshot() {
  if (!root.value || busy.value) return
  if (!window.confirm('从云端快照恢复会覆盖本地同名文件；内容不同时会先保留冲突副本。继续吗？')) return
  busy.value = true
  snapshotNotice.value = ''
  error.value = ''
  try {
    const count = await invoke<number>('markdown-vault-snapshot-restore', { root: root.value })
    snapshotNotice.value = `快照恢复完成，共写入 ${count} 个文件。`
  } catch (err: any) {
    error.value = err?.message || '恢复快照失败'
  } finally {
    busy.value = false
  }
}

async function scan() {
  if (!root.value || busy.value) return
  busy.value = true
  notice.value = ''
  error.value = ''
  try {
    const summary = await invoke<ScanSummary>('markdown-vault-scan', { root: root.value })
    notice.value = `索引完成：${summary.files} 个文件，${summary.blocks} 个块，更新 ${summary.changed}，移除 ${summary.removed}。`
  } catch (err: any) {
    error.value = err?.message || '索引失败'
  } finally {
    busy.value = false
  }
}

async function pickMigrateTarget() {
  const picked = await open({ directory: true, multiple: false, title: '选择迁移目标文件夹' })
  if (typeof picked === 'string') {
    migrateTarget.value = picked
    preview.value = null
    migrateNotice.value = ''
    migrateError.value = ''
  }
}

async function previewMigration() {
  if (!migrateTarget.value || busy.value) return
  busy.value = true
  migrateNotice.value = ''
  migrateError.value = ''
  try {
    preview.value = await invoke<MigratePreview>('markdown-vault-migrate-preview', {
      target: migrateTarget.value,
    })
  } catch (err: any) {
    migrateError.value = err?.message || '预览失败'
  } finally {
    busy.value = false
  }
}

async function runMigration() {
  if (!migrateTarget.value || busy.value) return
  if (!window.confirm('将把数据库中的笔记写入目标文件夹，已存在的文件会跳过。继续吗？')) return
  busy.value = true
  migrateNotice.value = ''
  migrateError.value = ''
  try {
    const report = await invoke<MigrateReport>('markdown-vault-migrate', {
      target: migrateTarget.value,
    })
    migrateNotice.value = `迁移完成：写入 ${report.written}，跳过 ${report.skipped}，失败 ${report.failed}。`
    if (report.errors.length > 0) {
      migrateError.value = report.errors.slice(0, 3).join('；')
    }
  } catch (err: any) {
    migrateError.value = err?.message || '迁移失败'
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.md-vault-section { display: flex; flex-direction: column; gap: 12px; }
.md-vault-section h3 { margin: 0; font-size: 15px; }
.md-vault-section h4 { margin: 0 0 8px; font-size: 13px; }
.md-vault-help { margin: 0; color: var(--text-secondary, #8a8a8a); font-size: 12px; line-height: 1.6; }
.md-vault-help code { font-size: 11px; }
.md-vault-box { border: 1px solid var(--border-color, #e5e5e5); border-radius: 12px; padding: 14px; display: flex; flex-direction: column; gap: 10px; background: color-mix(in srgb, var(--bg-secondary, #fff) 72%, transparent); }
.md-vault-row { display: flex; align-items: baseline; gap: 10px; min-width: 0; }
.md-vault-label { flex: 0 0 auto; color: var(--text-secondary, #8a8a8a); font-size: 12px; }
.md-vault-path { min-width: 0; overflow-wrap: anywhere; color: var(--text-primary); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; }
.md-vault-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.md-vault-btn { border: 1px solid var(--border-color, #d9d9d9); background: var(--bg-secondary, #fff); color: inherit; border-radius: 8px; padding: 7px 12px; font-size: 12px; cursor: pointer; }
.md-vault-btn.primary { background: var(--accent-color, #2f6fed); border-color: transparent; color: #fff; }
.md-vault-btn.danger { color: #c0392b; }
.md-vault-btn:disabled { opacity: .55; cursor: not-allowed; }
.md-vault-notice { margin: 0; color: #1d7a46; font-size: 12px; }
.md-vault-error { margin: 0; color: #c0392b; font-size: 12px; }
.md-vault-preview { display: flex; flex-direction: column; gap: 6px; font-size: 12px; }
.md-vault-preview p { margin: 0; }
.md-vault-preview ul { margin: 0; padding-left: 18px; color: var(--text-secondary, #8a8a8a); }
.md-vault-qr { display: flex; align-items: center; justify-content: center; padding: 8px; background: #fff; border-radius: 10px; }
.md-vault-qr svg { width: 240px; height: 240px; }
.md-vault-textarea { width: 100%; box-sizing: border-box; padding: 8px 10px; border: 1px solid var(--border-color, #d9d9d9); border-radius: 8px; background: var(--bg-primary, #fff); color: inherit; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; line-height: 1.5; resize: vertical; overflow-wrap: anywhere; }
.md-vault-warning { color: #b26a00; }
</style>

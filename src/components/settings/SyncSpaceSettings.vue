<template>
  <div class="sync-space-section">
    <h3>同步</h3>
    <p class="sync-help">
      填写 WebDAV 后，Mac 点「添加设备」显示二维码，Android 扫码即可同步。
      不需要添加子目录，Woo 会自己创建云端目录。
    </p>

    <div class="sync-box">
      <h4>WebDAV</h4>
      <label class="sync-field">
        <span>服务商</span>
        <select v-model="providerId" @change="applyProvider">
          <option v-for="provider in WEBDAV_PROVIDERS" :key="provider.id" :value="provider.id">
            {{ provider.label }}
          </option>
        </select>
      </label>
      <label class="sync-field">
        <span>服务器地址</span>
        <input
          v-model="endpoint"
          type="url"
          :placeholder="currentProvider.endpointPlaceholder"
          autocomplete="off"
          spellcheck="false"
        />
      </label>
      <label class="sync-field">
        <span>账户</span>
        <input v-model="username" type="text" autocomplete="username" spellcheck="false" />
      </label>
      <label class="sync-field">
        <span>应用密码</span>
        <input
          v-model="password"
          type="password"
          :placeholder="config?.account.hasPassword ? '已保存，留空不改' : 'WebDAV 应用密码'"
          autocomplete="new-password"
        />
      </label>
      <p class="sync-help">{{ currentProvider.passwordHint }}</p>
      <div class="sync-actions">
        <button class="sync-btn primary" :disabled="busy" @click="saveAccount">
          {{ busy ? '正在连接…' : '保存' }}
        </button>
      </div>
      <p v-if="config?.account.configured" class="sync-help">
        已保存：{{ config.account.username }} @ {{ config.account.endpoint }}
      </p>
    </div>

    <p v-if="config?.legacyNotice" class="sync-notice">{{ config.legacyNotice }}</p>
    <p v-if="config?.notice" class="sync-notice">{{ config.notice }}</p>
    <p v-if="notice" class="sync-notice">{{ notice }}</p>
    <p v-if="error" class="sync-error">{{ error }}</p>

    <div v-if="config?.account.configured" class="sync-box">
      <div class="sync-section-head">
        <h4>设备</h4>
        <button class="sync-btn small" :disabled="busy" @click="addDevice">
          {{ busy ? '生成中…' : '添加设备' }}
        </button>
      </div>
      <p class="sync-help">
        点「添加设备」生成一次性二维码，60 秒内有效。二维码包含 WebDAV 账号和同步密钥，
        等同于临时钥匙，不要公开发送。
      </p>
      <div v-if="qrSvg" class="sync-qr-wrap">
        <div class="sync-qr" v-html="qrSvg"></div>
        <p class="sync-help">用 Android 版「同步 → 扫码添加设备」扫描。</p>
        <textarea v-model="qrPayload" class="share-input" rows="3" readonly></textarea>
        <div class="sync-actions">
          <button class="sync-btn" @click="copyPayload">复制配对串</button>
          <button class="sync-btn" :disabled="busy" @click="addDevice">重新生成</button>
        </div>
      </div>
      <p v-if="config.identity.configured" class="sync-help">
        本机：{{ config.identity.deviceName }} · {{ platformLabel(config.identity.platform) }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import webdavSpaceApi, { type WebdavSpaceConfigView } from '../../services/webdavSpaceApi'
import { invoke } from '../../services/api'
import {
  WEBDAV_PROVIDERS,
  findProvider,
  matchProvider,
} from '../../config/webdavProviders'

interface PairingCreated {
  payload: string
  svg: string
  expiresAt: number
}

const config = ref<WebdavSpaceConfigView | null>(null)
const providerId = ref('jianguoyun')
const endpoint = ref('https://dav.jianguoyun.com/dav')
const username = ref('')
const password = ref('')
const busy = ref(false)
const notice = ref('')
const error = ref('')
const qrSvg = ref('')
const qrPayload = ref('')

const currentProvider = computed(() => findProvider(providerId.value))

function platformLabel(platform: string) {
  return ({ macos: 'macOS', windows: 'Windows', linux: 'Linux', android: 'Android', ios: 'iOS' } as Record<string, string>)[platform] || platform
}

function applyProvider() {
  const provider = currentProvider.value
  if (provider.endpoint) endpoint.value = provider.endpoint
  else endpoint.value = ''
}

async function loadConfig() {
  config.value = await webdavSpaceApi.getConfig()
  if (config.value.account.endpoint) {
    endpoint.value = config.value.account.endpoint
    username.value = config.value.account.username
    providerId.value = matchProvider(config.value.account.endpoint).id
  } else if (!endpoint.value) {
    endpoint.value = currentProvider.value.endpoint || 'https://dav.jianguoyun.com/dav'
  }
}

async function saveAccount() {
  if (busy.value) return
  busy.value = true
  notice.value = ''
  error.value = ''
  try {
    await webdavSpaceApi.connectAccount(endpoint.value, username.value, password.value || undefined)
    password.value = ''
    await loadConfig()
    notice.value = 'WebDAV 已保存。'
  } catch (err: any) {
    error.value = err?.message || '保存 WebDAV 失败'
  } finally {
    busy.value = false
  }
}

async function addDevice() {
  if (busy.value || !config.value?.account.configured) return
  busy.value = true
  error.value = ''
  qrSvg.value = ''
  qrPayload.value = ''
  try {
    if (!config.value.identity.configured) {
      await webdavSpaceApi.createSpace(config.value.identity.deviceName || 'Mac')
      await loadConfig()
    }
    const created = await invoke<PairingCreated>('markdownVaultPairingCreate')
    qrSvg.value = created.svg
    qrPayload.value = created.payload
  } catch (err: any) {
    error.value = err?.message || '生成二维码失败'
  } finally {
    busy.value = false
  }
}

async function copyPayload() {
  if (!qrPayload.value) return
  try {
    await navigator.clipboard.writeText(qrPayload.value)
    notice.value = '配对串已复制。'
  } catch {
    notice.value = '复制失败，请手动选择文本。'
  }
}

onMounted(async () => {
  try {
    await loadConfig()
  } catch (err: any) {
    error.value = err?.message || '读取同步配置失败'
  }
})
</script>

<style scoped>
.sync-space-section h3 { font-size: 14px; font-weight: 600; color: var(--text-primary); margin: 0 0 12px; }
.sync-help { margin: 6px 0; color: var(--text-secondary); font-size: 12px; line-height: 1.6; }
.sync-box { padding: 14px; margin-bottom: 14px; border: 1px solid var(--border-primary); border-radius: 10px; background: var(--bg-surface); }
.sync-box h4 { margin: 0 0 10px; color: var(--text-primary); font-size: 13px; }
.sync-field { display: flex; align-items: center; gap: 12px; margin-bottom: 10px; color: var(--text-secondary); font-size: 12px; }
.sync-field > span { width: 72px; flex: 0 0 auto; }
.sync-field input, .sync-field select { flex: 1; min-width: 0; padding: 7px 9px; border: 1px solid var(--border-primary); border-radius: 6px; background: var(--bg-primary); color: var(--text-primary); font-size: 12px; }
.sync-field select { max-width: 180px; }
.sync-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
.sync-btn { padding: 7px 11px; border: 1px solid var(--border-primary); border-radius: 6px; background: var(--bg-surface); color: var(--text-secondary); cursor: pointer; font-size: 12px; }
.sync-btn.primary { border-color: var(--accent); background: var(--accent); color: #fff; }
.sync-btn.small { padding: 4px 9px; font-size: 11px; }
.sync-btn:disabled { cursor: default; opacity: .5; }
.sync-section-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.sync-notice { color: var(--accent); font-size: 12px; line-height: 1.6; }
.sync-error { color: #c0392b; font-size: 12px; line-height: 1.6; }
.sync-qr-wrap { display: flex; flex-direction: column; align-items: center; gap: 8px; margin-top: 10px; }
.sync-qr { width: 220px; height: 220px; padding: 10px; border-radius: 8px; background: #fff; }
.sync-qr :deep(svg) { width: 100%; height: 100%; }
.share-input { width: 100%; padding: 7px; border: 1px solid var(--border-primary); border-radius: 6px; background: var(--bg-primary); color: var(--text-secondary); font: 11px/1.5 ui-monospace, SFMono-Regular, Menlo, monospace; resize: vertical; }
</style>

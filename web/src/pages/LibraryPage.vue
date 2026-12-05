<script setup>
import { computed, onMounted, reactive, ref } from 'vue'
import { Button, ProgressRing, TextBox } from 'winuionweb'
import { api } from '../api'

const emit = defineEmits(['open'])

const books = ref([])
const loading = ref(true)
const error = ref('')
const query = ref('')
const fileInput = ref(null)
const ctx = reactive({ show: false, x: 0, y: 0, book: null })
const confirmDelete = reactive({ open: false, book: null })
const importing = ref(false)

const filtered = computed(() => {
  const text = query.value.trim().toLowerCase()
  if (!text) return books.value
  return books.value.filter(
    (book) =>
      (book.title || '').toLowerCase().includes(text) ||
      (book.author || '').toLowerCase().includes(text),
  )
})

async function reload() {
  loading.value = true
  error.value = ''
  try {
    books.value = await api.books()
  } catch (e) {
    error.value = e.message || '书架加载失败'
  } finally {
    loading.value = false
  }
}

function openBook(book) {
  emit('open', book.id)
}

function pickFile() {
  fileInput.value?.click()
}

async function onFilePicked(event) {
  const file = event.target.files?.[0]
  event.target.value = ''
  if (!file) return
  importing.value = true
  try {
    await api.importBook(file)
    await reload()
  } catch (e) {
    error.value = e.message || '导入失败'
  } finally {
    importing.value = false
  }
}

function onCardContext(event, book) {
  ctx.show = true
  ctx.x = event.clientX
  ctx.y = event.clientY
  ctx.book = book
}

function closeContext() {
  ctx.show = false
}

function askDelete() {
  confirmDelete.book = ctx.book
  confirmDelete.open = true
  ctx.show = false
}

async function doDelete() {
  const book = confirmDelete.book
  confirmDelete.open = false
  if (!book) return
  try {
    await api.deleteBook(book.id)
    await reload()
  } catch (e) {
    error.value = e.message || '删除失败'
  }
}

function onSearchKey(event) {
  if (event.key === 'Escape') {
    query.value = ''
  } else if (event.key === 'Enter' && filtered.value.length > 0) {
    openBook(filtered.value[0])
  }
}

function coverUrl(book) {
  return api.coverUrl(book.id)
}

onMounted(() => {
  document.addEventListener('click', closeContext)
  reload()
})
</script>

<template>
  <div class="library" @click="closeContext">
    <div class="library-header">
      <div>
        <div class="library-title">我的书架</div>
        <div class="library-subtitle">导入 EPUB 电子书，浏览器里阅读与朗读；右键卡片可删除。</div>
      </div>
      <div class="spacer"></div>
      <div class="library-toolbar">
        <TextBox
          class="library-search"
          :Width="240"
          :Text="query"
          PlaceholderText="搜索书名 / 作者"
          @update:Text="(value) => (query = value)"
          @keydown="onSearchKey"
        />
        <Button :Content="importing ? '导入中…' : '导入 EPUB'" :IsEnabled="!importing" @Click="pickFile" />
        <input ref="fileInput" type="file" accept=".epub" style="display: none" @change="onFilePicked" />
      </div>
    </div>

    <div class="library-grid-wrap">
      <div v-if="error" class="library-empty">
        <div class="big">⚠</div>
        <div>{{ error }}</div>
        <Button :Content="'重试'" @Click="reload" />
      </div>
      <div v-else-if="loading" class="library-empty">
        <ProgressRing :IsActive="true" />
        <div>正在加载书架…</div>
      </div>
      <div v-else-if="filtered.length === 0" class="library-empty">
        <div class="big">📚</div>
        <div>{{ query ? '没有找到匹配的书籍' : '书架还是空的' }}</div>
        <div style="font-size: 13px; opacity: 0.8">
          {{ query ? '换个关键词试试，或清空搜索框' : '点击右上角“导入 EPUB”添加第一本书' }}
        </div>
      </div>
      <div v-else class="book-grid">
        <div
          v-for="book in filtered"
          :key="book.id"
          class="book-card"
          @click="openBook(book)"
          @contextmenu.prevent="onCardContext($event, book)"
        >
          <div class="book-cover">
            <img v-if="book.coverPath" :src="coverUrl(book)" :alt="book.title" @error="(e) => (e.target.style.display = 'none')" />
            <span v-else>{{ (book.title || '书')[0] }}</span>
          </div>
          <div class="book-title">{{ book.title }}</div>
          <div class="book-author">{{ book.author || '未知作者' }}</div>
          <div class="book-progress">
            共 {{ book.chapterCount }} 章 · 已读第 {{ Math.min((book.lastChapterIndex || 0) + 1, book.chapterCount) }} 章
          </div>
        </div>
      </div>
    </div>

    <div v-if="ctx.show" class="context-menu" :style="{ left: ctx.x + 'px', top: ctx.y + 'px' }" @click.stop>
      <div class="item" @click="askDelete">删除《{{ ctx.book?.title }}》</div>
    </div>

    <div v-if="confirmDelete.open" class="modal-overlay" @click.self="confirmDelete.open = false">
      <div class="modal">
        <div class="modal-title">删除确认</div>
        <div>确定要从书架删除《{{ confirmDelete.book?.title }}》吗？阅读进度与书签也会一并删除。</div>
        <div class="modal-actions">
          <Button :Content="'删除'" @Click="doDelete" />
          <Button :Content="'取消'" @Click="confirmDelete.open = false" />
        </div>
      </div>
    </div>
  </div>
</template>

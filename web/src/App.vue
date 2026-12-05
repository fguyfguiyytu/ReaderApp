<script setup>
import { ref } from 'vue'
import LibraryPage from './pages/LibraryPage.vue'
import ReaderPage from './pages/ReaderPage.vue'

const page = ref('library')
const bookId = ref('')
const appTheme = ref('dark')

function openBook(id) {
  bookId.value = id
  page.value = 'reader'
}

function backToLibrary() {
  page.value = 'library'
}
</script>

<template>
  <div class="app-root win-theme-scope" :class="appTheme === 'light' ? 'theme-light' : 'theme-dark'">
    <LibraryPage v-if="page === 'library'" @open="openBook" />
    <ReaderPage v-else :book-id="bookId" @back="backToLibrary" />
  </div>
</template>

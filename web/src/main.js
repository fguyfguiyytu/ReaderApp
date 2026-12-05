import { createApp } from 'vue'
import WinUIOnWeb from 'winuionweb'
import 'winuionweb/style.css'
import './styles.css'
import App from './App.vue'

// WinUIonWeb：Vue 3 的 WinUI 风格控件库（GPL-3.0-only）。
// 本 WebUI 使用其 Button / CheckBox / TextBox / PasswordBox / ContentDialog /
// InfoBar / ProgressRing / SplitView 等控件，并复用其主题 CSS 变量。
createApp(App).use(WinUIOnWeb, { locale: 'zh-CN' }).mount('#app')

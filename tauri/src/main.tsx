import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import { tauriClient } from './ipc/client'
import './themes/themes.css'
import './index.css'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App api={tauriClient} />
  </StrictMode>,
)

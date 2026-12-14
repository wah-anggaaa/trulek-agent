import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@fontsource-variable/manrope'
import '@fontsource-variable/azeret-mono'
import './styles.css'
import { App } from './App'
import { createBridge } from './lib/ipc'
import { initMotion, installMotionPause } from './lib/motion'

initMotion()
installMotionPause()

const bridge = await createBridge()
createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App bridge={bridge} />
  </StrictMode>,
)

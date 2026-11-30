/**
 * Renderer entry point. Mounts the root `App` component into `#root` inside
 * React.StrictMode and pulls in the global stylesheet.
 */

import React from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import './index.css'

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)

import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import './App.css'

function App() {
  const [count, setCount] = useState(0)

  async function greet() {
    // Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
    setCount((count) => count + 1)
  }

  return (
    <div className="container">
      <h1>SPIVAC</h1>
      <div className="card">
        <button onClick={greet}>
          count is {count}
        </button>
      </div>
      <p>
        Spectral Information Visual Aid for Composers
      </p>
    </div>
  )
}

export default App

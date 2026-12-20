import { useEffect, useLayoutEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"

interface Launcher {
  name: string
  description: string
  file: string
  maintainer: string | null
}

interface Props {
  onClose: () => void
  onUse: (file: string) => void
}

export function CommunityScripts({ onClose, onUse }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [scripts, setScripts] = useState<Launcher[]>([])
  const [selected, setSelected] = useState<Launcher | null>(null)
  const [source, setSource] = useState("")
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState("")

  useLayoutEffect(() => {
    const modal = dialog.current!
    modal.showModal()
    return () => modal.close()
  }, [])

  useEffect(() => {
    let cancelled = false
    async function load() {
      try {
        if (selected) {
          const text = await invoke<string>("preview_launcher", { file: selected.file })
          if (!cancelled) setSource(text)
        } else {
          const list = await invoke<Launcher[]>("community_launchers")
          if (!cancelled) setScripts(list)
        }
      } catch (e) {
        if (!cancelled) setError(String(e))
      } finally {
        if (!cancelled) setLoading(false)
      }
    }
    if (loading) load()
    return () => { cancelled = true }
  }, [selected, loading])

  function browse(script: Launcher | null) {
    setError("")
    setSource("")
    setLoading(script !== null)
    setSelected(script)
  }

  async function install() {
    if (!selected || !source || saving) return
    setSaving(true)
    setError("")
    try {
      const file = await invoke<string>("install_launcher", { file: selected.file, source })
      onUse(file)
    } catch (e) {
      setError(String(e))
      setSaving(false)
    }
  }

  return (
    <dialog
      ref={dialog}
      className="community-scripts"
      aria-labelledby="community-title"
      onCancel={(event) => {
        event.preventDefault()
        if (!saving) onClose()
      }}
    >
      <h3 id="community-title">{selected?.name ?? "Community scripts"}</h3>
      <div aria-busy={loading}>
        {loading ? (
          <p role="status" className="script-loading">
            <span aria-hidden="true" />
            {selected ? "Loading script from GitHub…" : "Loading scripts from GitHub…"}
          </p>
        ) : error && !source ? (
          <div className="script-load-error">
            <p role="alert">{error}</p>
            <button
              className="browse-btn"
              onClick={() => {
                setError("")
                setLoading(true)
              }}
            >
              Retry
            </button>
          </div>
        ) : selected ? (
          <>
            <p>{selected.description}</p>
            <pre tabIndex={0}><code>{source}</code></pre>
            <p>Ovim saves a local copy and runs it the next time you open Edit Popup.</p>
            {error && <p role="alert">{error}</p>}
          </>
        ) : scripts.length === 0 ? (
          <p>No community scripts yet.</p>
        ) : (
          <ul>
            {scripts.map((script) => (
              <li key={script.file}>
                <div>
                  <strong>{script.name}</strong>
                  {script.maintainer && <span> by @{script.maintainer}</span>}
                  <p>{script.description}</p>
                </div>
                <button
                  className="browse-btn"
                  aria-label={`Preview ${script.name}`}
                  onClick={() => browse(script)}
                >
                  Preview
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
      <footer>
        {selected && (
          <button className="browse-btn" disabled={saving} onClick={() => browse(null)}>
            Back
          </button>
        )}
        <button className="browse-btn" disabled={saving} onClick={onClose}>
          {selected ? "Cancel" : "Keep current script"}
        </button>
        {source && (
          <button className="edit-script-btn" disabled={saving} onClick={install}>
            {saving ? "Saving…" : "Use script"}
          </button>
        )}
      </footer>
    </dialog>
  )
}

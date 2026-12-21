import { useEffect, useLayoutEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { openUrl } from "@tauri-apps/plugin-opener"
import { ShellPreview } from "./ShellPreview"

interface Launcher {
  name: string
  description: string
  file: string
  maintainer: string | null
}

interface Props {
  launcher: string
  onClose: () => void
  onUse: (file: string) => void
}

export function CommunityScripts({ launcher, onClose, onUse }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [scripts, setScripts] = useState<Launcher[]>([])
  const [selected, setSelected] = useState<Launcher | null>(null)
  const [source, setSource] = useState("")
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState("")
  // A local copy may have a numbered suffix if a previous version was edited.
  const baseName = launcher.replace(/-(?:[2-9]|[1-9]\d+)\.sh$/, ".sh")
  const current = scripts.find((script) => script.file === launcher)
    ?? scripts.find((script) => script.file === baseName)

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

  async function openOnGitHub() {
    if (!selected) return
    setError("")
    try {
      await openUrl(`https://github.com/tonisives/ovim/blob/main/docs/examples/${selected.file}`)
    } catch {
      setError("Couldn’t open GitHub in your browser.")
    }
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
      className={selected ? "community-scripts script-preview" : "community-scripts"}
      aria-labelledby="community-title"
      onCancel={(event) => {
        event.preventDefault()
        if (!saving) onClose()
      }}
    >
      <header>
        <h3 id="community-title">{selected?.name ?? "Community scripts"}</h3>
        {source && <button disabled={saving} onClick={openOnGitHub}>Open on GitHub</button>}
      </header>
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
            <ShellPreview source={source} />
            <p>Ovim saves a local copy and runs it the next time you open Edit Popup.</p>
            {error && <p role="alert">{error}</p>}
          </>
        ) : scripts.length === 0 ? (
          <p>No community scripts yet.</p>
        ) : (
          <ul>
            {scripts.map((script) => (
              <li key={script.file} aria-current={script === current || undefined}>
                <div>
                  <strong>{script.name}</strong>
                  {script.maintainer && <span> by @{script.maintainer}</span>}
                  {script === current && <span className="current-script">Current</span>}
                  <p>{script.description}</p>
                </div>
                <button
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
          <button className="script-back" disabled={saving} onClick={() => browse(null)}>
            Back
          </button>
        )}
        <button disabled={saving} onClick={onClose}>
          {selected ? "Cancel" : "Keep current script"}
        </button>
        {source && (
          <button className="btn-primary" disabled={saving} onClick={install}>
            {saving ? "Saving…" : "Use script"}
          </button>
        )}
      </footer>
    </dialog>
  )
}

import { useEffect, useState, useCallback } from "react"
import { listen } from "@tauri-apps/api/event"
import { invoke } from "@tauri-apps/api/core"
import { openUrl } from "@tauri-apps/plugin-opener"
import { Widget } from "./widgets"
import { applyWindowSettings } from "./windowPosition"
import type { VimMode, Settings, ModeColors, RowItem } from "./types"

interface PendingUpdate {
  version: string
}

type ClickAction = "Click" | "RightClick" | "CmdClick" | "DoubleClick"

const defaultColors: ModeColors = {
  insert: { r: 74, g: 144, b: 217 },
  normal: { r: 232, g: 148, b: 74 },
  visual: { r: 155, g: 109, b: 215 },
}

export function Indicator() {
  const [mode, setMode] = useState<VimMode>("insert")
  const [settings, setSettings] = useState<Settings | null>(null)
  const [isHoverable, setIsHoverable] = useState(false)
  const [isHovered, setIsHovered] = useState(false)
  const [pendingUpdate, setPendingUpdate] = useState<PendingUpdate | null>(null)
  const [clickModeActive, setClickModeActive] = useState(false)
  const [clickAction, setClickAction] = useState<ClickAction>("Click")

  useEffect(() => {
    invoke<Settings>("get_settings")
      .then(async (s) => {
        setSettings(s)
        await applyWindowSettings(s)
      })
      .catch((e) => console.error("Failed to get settings:", e))

    const unlistenSettings = listen<Settings>("settings-changed", async (event) => {
      setSettings(event.payload)
      await applyWindowSettings(event.payload)
    })

    // Monitors plugged in/unplugged or rearranged: re-place this indicator on its display.
    const unlistenDisplays = listen("indicator-displays-changed", async () => {
      try {
        await applyWindowSettings(await invoke<Settings>("get_settings"))
      } catch (e) {
        console.error("Failed to re-position indicator:", e)
      }
    })

    return () => {
      unlistenSettings.then((fn) => fn())
      unlistenDisplays.then((fn) => fn())
    }
  }, [])

  useEffect(() => {
    invoke<string>("get_vim_mode")
      .then((m) => setMode(m as VimMode))
      .catch((e) => console.error("Failed to get initial mode:", e))

    const unlisten = listen<string>("mode-change", (event) => {
      setMode(event.payload as VimMode)
    })

    return () => {
      unlisten.then((fn) => fn())
    }
  }, [])

  // Poll for mouse position and Cmd key state
  useEffect(() => {
    let intervalId: ReturnType<typeof setInterval> | null = null
    let lastHoverState = false
    let lastCmdState = false

    const checkState = async () => {
      try {
        // Always check if mouse is over indicator
        const mouseOver = await invoke<boolean>("is_mouse_over_indicator")

        // Update hover state
        if (mouseOver !== lastHoverState) {
          lastHoverState = mouseOver
          setIsHovered(mouseOver)
        }

        // Only check Cmd key and update window when hovering
        if (mouseOver) {
          const cmdPressed = await invoke<boolean>("is_command_key_pressed")

          if (cmdPressed !== lastCmdState) {
            lastCmdState = cmdPressed
            setIsHoverable(cmdPressed)
            await invoke("set_indicator_ignores_mouse", { ignore: !cmdPressed })
          }
        } else {
          // Reset when not hovering
          if (lastCmdState) {
            lastCmdState = false
            setIsHoverable(false)
            await invoke("set_indicator_ignores_mouse", { ignore: true })
          }
        }
      } catch (e) {
        console.error("Failed to check state:", e)
      }
    }

    // Poll every 100ms
    intervalId = setInterval(checkState, 100)

    return () => {
      if (intervalId) {
        clearInterval(intervalId)
      }
      // Reset to ignore mouse events when component unmounts
      invoke("set_indicator_ignores_mouse", { ignore: true }).catch(() => {})
    }
  }, []) // No dependencies - run once

  // Listen for update-installed events
  useEffect(() => {
    const unlisten = listen<PendingUpdate>("update-installed", (event) => {
      setPendingUpdate(event.payload)
      // Make window clickable when update is available
      invoke("set_indicator_clickable", { clickable: true }).catch((e) =>
        console.error("Failed to make indicator clickable:", e)
      )
    })

    return () => {
      unlisten.then((fn) => fn())
    }
  }, [])

  // Listen for click mode events
  useEffect(() => {
    const unlistenActivated = listen("click-mode-activated", () => {
      setClickModeActive(true)
      setClickAction("Click") // Reset to default on activation
    })

    const unlistenDeactivated = listen("click-mode-deactivated", () => {
      setClickModeActive(false)
      setClickAction("Click")
    })

    const unlistenActionChanged = listen<ClickAction>("click-action-changed", (event) => {
      setClickAction(event.payload)
    })

    return () => {
      unlistenActivated.then((fn) => fn())
      unlistenDeactivated.then((fn) => fn())
      unlistenActionChanged.then((fn) => fn())
    }
  }, [])

  const handleRestartClick = async (e: React.MouseEvent) => {
    e.preventDefault()
    e.stopPropagation()
    // Open GitHub releases page
    const url = `https://github.com/tonisives/ovim/releases/tag/v${pendingUpdate?.version}`
    await openUrl(url).catch((err) => console.error("Failed to open releases:", err))
    // Small delay to ensure browser opens before restart
    setTimeout(() => {
      invoke("restart_app").catch((e) => console.error("Failed to restart:", e))
    }, 500)
  }

  const modeChar = mode === "insert" ? "i" : mode === "normal" ? "n" : "v"
  const opacity = settings?.indicator_opacity ?? 0.9
  const colors = settings?.mode_colors ?? defaultColors
  const color = colors[mode]
  const bgColor = `rgb(${color.r}, ${color.g}, ${color.b})`

  const fontFamily = settings?.indicator_font ?? "system-ui, -apple-system, sans-serif"
  const rows: RowItem[] = settings?.indicator_rows ?? [{ type: "ModeChar", size: 2 }]

  const gridTemplateRows = rows
    .map((row) => (row.type === "ModeChar" ? `${row.size}fr` : "auto"))
    .join(" ")

  const handleOpenSettings = useCallback(async () => {
    try {
      await invoke("open_settings_window")
    } catch (e) {
      console.error("Failed to open settings:", e)
    }
  }, [])

  const handleHideIndicator = useCallback(async (e: React.MouseEvent) => {
    e.preventDefault()
    e.stopPropagation()
    try {
      await invoke("toggle_indicator_visible")
    } catch (err) {
      console.error("Failed to toggle indicator:", err)
    }
  }, [])

  // Show overlay when hovering
  const showOverlay = isHovered

  return (
    <div
      style={{
        width: "100%",
        height: "100%",
        display: "grid",
        gridTemplateRows,
        alignItems: "center",
        justifyItems: "center",
        background: bgColor,
        borderRadius: "8px",
        fontFamily,
        color: "white",
        boxSizing: "border-box",
        overflow: "hidden",
        padding: "4px 4px 5px 4px",
        opacity,
        cursor: isHoverable ? "pointer" : "default",
        position: "relative",
      }}
      onClick={isHoverable ? handleOpenSettings : undefined}
    >
      {/* Update badge overlay - covers entire indicator */}
      {pendingUpdate && (
        <button
          onClick={handleRestartClick}
          title={`Update to v${pendingUpdate.version} ready - click to restart`}
          style={{
            position: "absolute",
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
            borderRadius: "8px",
            background: "#30d158",
            border: "none",
            cursor: "pointer",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: "20px",
            fontWeight: "bold",
            color: "white",
            zIndex: 10,
            padding: 0,
          }}
        >
          ^
        </button>
      )}

      {/* Click mode overlay - shows action shortcuts */}
      {clickModeActive && (
        <div
          style={{
            position: "absolute",
            inset: 0,
            background: "rgba(0, 0, 0, 0.85)",
            borderRadius: "8px",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: "3px",
            zIndex: 15,
            padding: "4px",
          }}
        >
          {/* Current action name */}
          <div style={{ fontSize: "11px", fontWeight: "bold" }}>
            {clickAction === "Click" && "click"}
            {clickAction === "RightClick" && "right"}
            {clickAction === "CmdClick" && "cmd"}
            {clickAction === "DoubleClick" && "double"}
          </div>
          {/* Action shortcuts - just the key to switch */}
          <div
            style={{
              display: "flex",
              gap: "3px",
              fontSize: "8px",
              opacity: 0.7,
            }}
          >
            <span style={{ opacity: clickAction === "RightClick" ? 1 : 0.5 }}>r</span>
            <span style={{ opacity: clickAction === "CmdClick" ? 1 : 0.5 }}>c</span>
            <span style={{ opacity: clickAction === "DoubleClick" ? 1 : 0.5 }}>d</span>
            <span style={{ opacity: clickAction === "Click" ? 1 : 0.5 }}>n</span>
          </div>
        </div>
      )}
      {rows.map((row, i) =>
        row.type === "ModeChar" ? (
          <div
            key={`mode-${i}`}
            style={{
              display: "grid",
              placeItems: "center",
              width: "100%",
              height: "100%",
            }}
          >
            <span
              style={{
                fontSize: `${row.size * 18}px`,
                fontWeight: "bold",
                textTransform: "uppercase",
                lineHeight: "0.75em",
                display: "block",
                transform: "translateY(1px)",
              }}
            >
              {modeChar}
            </span>
          </div>
        ) : (
          <Widget
            key={`widget-${i}`}
            type={row.widget_type}
            fontFamily={fontFamily}
            shellWidgets={settings?.shell_widgets}
          />
        ),
      )}

      {/* Hide button - top right, visible on hover */}
      {showOverlay && isHoverable && (
        <button
          onClick={handleHideIndicator}
          title="Hide indicator"
          style={{
            position: "absolute",
            top: 2,
            right: 2,
            width: 14,
            height: 14,
            padding: 0,
            margin: 0,
            background: "rgba(0, 0, 0, 0.5)",
            border: "none",
            borderRadius: "50%",
            cursor: "pointer",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            zIndex: 20,
          }}
        >
          <svg
            width="9"
            height="9"
            viewBox="0 0 24 24"
            fill="none"
            stroke="white"
            strokeWidth="2.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z" />
            <circle cx="12" cy="12" r="3" />
          </svg>
        </button>
      )}

      {/* Settings overlay when hovering */}
      {showOverlay && (
        <div
          style={{
            position: "absolute",
            inset: 0,
            background: "rgba(0, 0, 0, 0.6)",
            borderRadius: "8px",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: "4px",
          }}
        >
          <svg
            width="20"
            height="20"
            viewBox="0 0 24 24"
            fill="none"
            stroke="white"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z" />
          </svg>
          {!isHoverable && (
            <span style={{ fontSize: "8px", opacity: 0.8 }}>hold Cmd</span>
          )}
        </div>
      )}
    </div>
  )
}

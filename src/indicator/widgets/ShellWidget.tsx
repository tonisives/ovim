import { useEffect, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { emit, listen } from "@tauri-apps/api/event"
import { getCurrentWindow } from "@tauri-apps/api/window"
import type { ShellWidgetConfig } from "../types"

interface Props {
  fontFamily: string
  config: ShellWidgetConfig
}

interface WidgetOutput {
  name: string
  output: string
}

export function ShellWidget({ fontFamily, config }: Props) {
  const [output, setOutput] = useState("-")
  const { name, script, script_path, interval_secs } = config

  useEffect(() => {
    let stopped = false
    if (getCurrentWindow().label !== "indicator") {
      // Subscribe first so a newly attached display can also receive the last result.
      const unlisten = listen<WidgetOutput>("shell-widget-output", ({ payload }) => {
        if (payload.name === name) setOutput(payload.output)
      })
      unlisten.then(() => {
        if (!stopped) return emit("shell-widget-request", name)
      })
      return () => {
        stopped = true
        unlisten.then((fn) => fn())
      }
    }

    // Only the primary indicator runs scripts, regardless of the display count.
    let latest: string | undefined
    let timer: ReturnType<typeof setInterval> | undefined
    const publish = (output: string) => emit("shell-widget-output", { name, output })
    const unlisten = listen<string>("shell-widget-request", ({ payload }) => {
      if (payload === name && latest !== undefined) return publish(latest)
    })

    const run = async () => {
      const result = await invoke<string>("run_shell_widget", {
        script: script ?? null,
        scriptPath: script_path ?? null,
      }).catch(() => "err")
      if (stopped) return
      latest = result || "-"
      setOutput(latest)
      await publish(latest)
    }

    unlisten.then(() => {
      if (stopped) return
      run()
      timer = setInterval(run, (interval_secs || 10) * 1000)
    })
    return () => {
      stopped = true
      clearInterval(timer)
      unlisten.then((fn) => fn())
    }
  }, [name, script, script_path, interval_secs])

  return (
    <div
      style={{
        fontSize: "9px",
        opacity: 0.9,
        fontFamily,
        whiteSpace: "nowrap",
        paddingTop: 3,
        paddingBottom: 3,
        overflow: "hidden",
        textOverflow: "clip",
        maxWidth: "100%",
      }}
    >
      {output}
    </div>
  )
}

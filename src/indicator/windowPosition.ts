import {
  getCurrentWindow,
  LogicalSize,
  LogicalPosition,
  availableMonitors,
} from "@tauri-apps/api/window"
import type { Settings, RowItem } from "./types"

const BASE_SIZE = 40
const WIDGET_ROW_HEIGHT = 12
const MODE_CHAR_ROW_HEIGHT = 22

function computeIndicatorHeight(rows: RowItem[], scale: number): number {
  let totalHeight = 0
  for (const row of rows) {
    if (row.type === "ModeChar") {
      totalHeight += row.size * MODE_CHAR_ROW_HEIGHT
    } else {
      totalHeight += WIDGET_ROW_HEIGHT
    }
  }
  return Math.round(totalHeight * scale) + 9
}

/// Which display this indicator window belongs to: "indicator" is the main display (0),
/// "indicator-N" is display N (created by the backend when "Show on all displays" is on).
function displayIndexForWindow(label: string): number {
  if (label === "indicator") return 0
  const n = Number(label.replace(/^indicator-/, ""))
  return Number.isInteger(n) && n > 0 ? n : 0
}

export async function applyWindowSettings(settings: Settings): Promise<void> {
  const window = getCurrentWindow()
  const displayIndex = displayIndexForWindow(window.label)

  if (
    !settings.enabled ||
    !settings.indicator_visible ||
    (displayIndex > 0 && !settings.indicator_all_displays)
  ) {
    await window.hide()
    return
  }
  const scale = settings.indicator_size
  const rows: RowItem[] = settings.indicator_rows ?? [{ type: "ModeChar", size: 2 }]

  const width = Math.round(BASE_SIZE * scale) - 4
  const height = computeIndicatorHeight(rows, scale)

  const monitors = await availableMonitors()
  const monitor = monitors[displayIndex]

  if (!monitor) {
    // Display was unplugged; the backend closes this window shortly.
    await window.hide()
    return
  }

  const screenWidth = monitor.size.width / monitor.scaleFactor
  const screenHeight = monitor.size.height / monitor.scaleFactor
  // Top-left corner of this display in global logical coordinates (0,0 for the main display).
  const originX = monitor.position.x / monitor.scaleFactor
  const originY = monitor.position.y / monitor.scaleFactor
  const padding = 20

  const { x, y } = calculatePosition(
    settings.indicator_position,
    screenWidth,
    screenHeight,
    width,
    height,
    padding,
    settings.indicator_offset_x ?? 0,
    settings.indicator_offset_y ?? 0,
  )

  try {
    await window.setSize(new LogicalSize(width, height))
    await window.setPosition(new LogicalPosition(Math.round(originX + x), Math.round(originY + y)))
  } catch (err) {
    console.error("Failed to apply window settings:", err)
  }

  // Only show if currently hidden to avoid stealing focus from other windows
  if (!(await window.isVisible())) {
    await window.show()
  }
}

function calculatePosition(
  position: number,
  screenWidth: number,
  screenHeight: number,
  width: number,
  height: number,
  padding: number,
  offsetX: number,
  offsetY: number,
): { x: number; y: number } {
  const col = position % 3
  const row = Math.floor(position / 3)

  let x: number
  let y: number

  switch (col) {
    case 0: // Left
      x = padding
      break
    case 1: // Middle
      x = (screenWidth - width) / 2
      break
    case 2: // Right
      x = screenWidth - width - padding
      break
    default:
      x = padding
  }

  switch (row) {
    case 0: // Top
      y = padding + 30 // Account for menu bar
      break
    case 1: // Bottom
      y = screenHeight - height - padding
      break
    default:
      y = padding + 30
  }

  return { x: x + offsetX, y: y + offsetY }
}

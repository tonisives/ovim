import type { ShellWidgetConfig, WidgetType } from "../types"
import { TimeWidget } from "./TimeWidget"
import { DateWidget } from "./DateWidget"
import { SelectionWidget } from "./SelectionWidget"
import { BatteryWidget } from "./BatteryWidget"
import { CapsLockWidget } from "./CapsLockWidget"
import { KeystrokeBufferWidget } from "./KeystrokeBufferWidget"
import { ShellWidget } from "./ShellWidget"

interface WidgetProps {
  type: WidgetType
  fontFamily: string
  shellWidgets?: ShellWidgetConfig[]
}

export function Widget({ type, fontFamily, shellWidgets }: WidgetProps) {
  if (type.startsWith("Shell:")) {
    const widgetName = type.slice("Shell:".length)
    const config = shellWidgets?.find((widget) => widget.name === widgetName)
    return config ? <ShellWidget key={widgetName} fontFamily={fontFamily} config={config} /> : null
  }

  switch (type) {
    case "None":
      return null
    case "Time":
      return <TimeWidget fontFamily={fontFamily} />
    case "Date":
      return <DateWidget fontFamily={fontFamily} />
    case "CharacterCount":
      return <SelectionWidget fontFamily={fontFamily} showChars showLines={false} />
    case "LineCount":
      return <SelectionWidget fontFamily={fontFamily} showChars={false} showLines />
    case "CharacterAndLineCount":
      return <SelectionWidget fontFamily={fontFamily} showChars showLines />
    case "Battery":
      return <BatteryWidget fontFamily={fontFamily} />
    case "CapsLock":
      return <CapsLockWidget fontFamily={fontFamily} />
    case "KeystrokeBuffer":
      return <KeystrokeBufferWidget fontFamily={fontFamily} />
    default:
      return null
  }
}

import AppKit
import Carbon.HIToolbox
import IOKit.ps
import ServiceManagement

extension Core {
    /// Tells the core about the computer: loads, battery, idle time and the names of open apps.
    func pushFacts() {
        var cpu = host_cpu_load_info()
        var n = mach_msg_type_number_t(MemoryLayout<host_cpu_load_info>.size / MemoryLayout<integer_t>.size)
        let host = mach_host_self()
        withUnsafeMutablePointer(to: &cpu) { p in
            p.withMemoryRebound(to: integer_t.self, capacity: Int(n)) { _ = host_statistics(host, HOST_CPU_LOAD_INFO, $0, &n) }
        }
        let t = cpu.cpu_ticks
        let idle = UInt64(t.2)
        let total = UInt64(t.0) + UInt64(t.1) + UInt64(t.2) + UInt64(t.3)

        var vm = vm_statistics64()
        n = mach_msg_type_number_t(MemoryLayout<vm_statistics64>.size / MemoryLayout<integer_t>.size)
        withUnsafeMutablePointer(to: &vm) { p in
            p.withMemoryRebound(to: integer_t.self, capacity: Int(n)) { _ = host_statistics64(host, HOST_VM_INFO64, $0, &n) }
        }
        mach_port_deallocate(mach_task_self_, host)
        let used = (UInt64(vm.active_count) + UInt64(vm.wire_count) + UInt64(vm.compressor_page_count)) * UInt64(getpagesize())
        let ram = min(100, used * 100 / max(1, ProcessInfo.processInfo.physicalMemory))

        // Only the time since the last key press or mouse move, not what it was.
        let away = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
        // App names only, and only when a profile has a rule about programs or might get one.
        let apps = NSWorkspace.shared.runningApplications
            .flatMap { [$0.localizedName, $0.executableURL?.lastPathComponent] }.compactMap { $0 }.joined(separator: "\n")
        pl_facts(idle, total, UInt32(ram), battery(), UInt64(ProcessInfo.processInfo.systemUptime), UInt32(max(0, min(away, 1e9))), apps)
    }

    private func battery() -> Int32 {
        guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let list = IOPSCopyPowerSourcesList(info)?.takeRetainedValue() as? [CFTypeRef] else { return -1 }
        for source in list {
            if let d = IOPSGetPowerSourceDescription(info, source)?.takeUnretainedValue() as? [String: Any],
               d[kIOPSTypeKey] as? String == kIOPSInternalBatteryType,
               let now = d[kIOPSCurrentCapacityKey] as? Int, let max = d[kIOPSMaxCapacityKey] as? Int, max > 0 {
                return Int32(now * 100 / max)
            }
        }
        return -1
    }
}

enum LoginItem {
    static var enabled: Bool { SMAppService.mainApp.status == .enabled }
    /// Returns an explanation if macOS refused.
    static func set(_ on: Bool) -> String? {
        do {
            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            return nil
        } catch {
            return t("macOS didn't allow changing the login item: {0}", error.localizedDescription)
        }
    }
}

/// Global shortcuts. This system call needs no accessibility permission and sees no other keys.
enum Hotkeys {
    private static var refs: [EventHotKeyRef] = []
    private static var handler: EventHandlerRef?
    private static let keys: [Character: Int] = [
        "A": kVK_ANSI_A, "B": kVK_ANSI_B, "C": kVK_ANSI_C, "D": kVK_ANSI_D, "E": kVK_ANSI_E, "F": kVK_ANSI_F, "G": kVK_ANSI_G,
        "H": kVK_ANSI_H, "I": kVK_ANSI_I, "J": kVK_ANSI_J, "K": kVK_ANSI_K, "L": kVK_ANSI_L, "M": kVK_ANSI_M, "N": kVK_ANSI_N,
        "O": kVK_ANSI_O, "P": kVK_ANSI_P, "Q": kVK_ANSI_Q, "R": kVK_ANSI_R, "S": kVK_ANSI_S, "T": kVK_ANSI_T, "U": kVK_ANSI_U,
        "V": kVK_ANSI_V, "W": kVK_ANSI_W, "X": kVK_ANSI_X, "Y": kVK_ANSI_Y, "Z": kVK_ANSI_Z,
        "0": kVK_ANSI_0, "1": kVK_ANSI_1, "2": kVK_ANSI_2, "3": kVK_ANSI_3, "4": kVK_ANSI_4,
        "5": kVK_ANSI_5, "6": kVK_ANSI_6, "7": kVK_ANSI_7, "8": kVK_ANSI_8, "9": kVK_ANSI_9,
    ]
    private static let functionKeys = [
        kVK_F1, kVK_F2, kVK_F3, kVK_F4, kVK_F5, kVK_F6, kVK_F7, kVK_F8, kVK_F9, kVK_F10,
        kVK_F11, kVK_F12, kVK_F13, kVK_F14, kVK_F15, kVK_F16, kVK_F17, kVK_F18, kVK_F19, kVK_F20,
    ]

    static func update() {
        refs.forEach { UnregisterEventHotKey($0) }
        refs = []
        if handler == nil {
            var type = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
            InstallEventHandler(GetApplicationEventTarget(), { _, event, _ in
                var id = EventHotKeyID()
                GetEventParameter(event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil, MemoryLayout<EventHotKeyID>.size, nil, &id)
                let which = id.id
                DispatchQueue.main.async {
                    if which == 1 { Core.shared.act("on", Core.shared.s.on ? 0 : 1) } else { Core.shared.act("next") }
                }
                return noErr
            }, 1, &type, nil, &handler)
        }
        var problem = ""
        for (id, g) in [(UInt32(1), Global.hotkeyToggle), (2, .hotkeyNext)] {
            let text = Core.shared.s.globals[g.rawValue].trimmingCharacters(in: .whitespaces)
            if text.isEmpty { continue }
            // The core answers with modifier flags (Alt 1, Ctrl 2, Shift 4, Cmd 8) and a key number.
            let parts = (Core.shared.send("hotkey", 0, text) ?? "").split(separator: " ").compactMap { Int($0) }
            var key: Int?
            if parts.count == 2 {
                key = parts[1] >= 0x70 ? functionKeys.dropFirst(parts[1] - 0x70).first : keys[Character(UnicodeScalar(UInt8(parts[1])))]
            }
            guard let key else {
                problem = t("\"{0}\" isn't a shortcut. Try Ctrl+Alt+H.", text)
                continue
            }
            var m = 0
            for (flag, carbon) in [(1, optionKey), (2, controlKey), (4, shiftKey), (8, cmdKey)] where parts[0] & flag != 0 { m |= carbon }
            var ref: EventHotKeyRef?
            let r = RegisterEventHotKey(UInt32(key), UInt32(m), EventHotKeyID(signature: 0x504C_4F50, id: id), GetApplicationEventTarget(), 0, &ref)
            if r == noErr, let ref { refs.append(ref) } else { problem = t("Another app already uses {0}.", text) }
        }
        Core.shared.send("note", 0, problem)
        Core.shared.refresh()
    }
}

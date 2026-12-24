// swift input_source.swift [ID …]: enables these keyboards or input methods, makes the last one the current one, and prints which one it was before.
// A program of its own, because macOS only allows that on the main thread, and tests have others.
import Carbon

func id(_ source: TISInputSource) -> String {
    Unmanaged<CFString>.fromOpaque(TISGetInputSourceProperty(source, kTISPropertyInputSourceID)).takeUnretainedValue() as String
}

print(id(TISCopyCurrentKeyboardInputSource().takeRetainedValue()))
for wanted in CommandLine.arguments.dropFirst() {
    let filter = [kTISPropertyInputSourceID as String: wanted] as CFDictionary
    guard let found = TISCreateInputSourceList(filter, true)?.takeRetainedValue() as? [TISInputSource], let source = found.first else {
        print("there is no \(wanted)")
        exit(1)
    }
    TISEnableInputSource(source)
    if wanted == CommandLine.arguments.last {
        let error = TISSelectInputSource(source)
        if error != noErr {
            print("\(wanted) can't be used: \(error)")
            exit(1)
        }
    }
}

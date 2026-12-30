import LocalAuthentication

/// The cases of `Unlocked`, by their numbers.
private func answer(_ error: Error?) -> Int32 {
    switch (error as? LAError)?.code {
    case .biometryNotEnrolled, .passcodeNotSet: return 2
    case .biometryNotAvailable: return 3
    default: return 1
    }
}

func ready() -> Int32 {
    var error: NSError?
    let isReady = LAContext().canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error)
    return isReady ? 0 : answer(error)
}

func ask(_ reason: String) async -> Int32 {
    let state = ready()
    if state != 0 { return state }
    let context = LAContext()
    return await withCheckedContinuation { given in
        context.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: reason) { isRight, error in
            given.resume(returning: isRight ? 0 : answer(error))
            // The question goes away with its context, so this keeps it until now.
            context.invalidate()
        }
    }
}

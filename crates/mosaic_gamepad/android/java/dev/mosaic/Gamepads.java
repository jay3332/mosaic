package dev.mosaic;

import android.app.Activity;
import android.app.Application;
import android.content.Context;
import android.hardware.input.InputManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Window;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.util.HashSet;
import java.util.Set;

/**
 * Gamepads. Once a program asks for them, it sees the events of its windows before the views do, and takes those of gamepads. Called by
 * crates/mosaic_gamepad/src/system/android.rs.
 */
final class Gamepads implements InputManager.InputDeviceListener, Application.ActivityLifecycleCallbacks {
    private static Gamepads made;

    private final InputManager devices;
    /** The numbers of those that are there. */
    private final Set<Integer> known = new HashSet<>();

    private Gamepads(Application app) {
        devices = (InputManager) app.getSystemService(Context.INPUT_SERVICE);
        devices.registerInputDeviceListener(this, null);
        app.registerActivityLifecycleCallbacks(this);
    }

    /** Somebody asks for gamepads. On any thread. */
    static void start(final Application app) {
        new Handler(Looper.getMainLooper()).post(() -> {
            if (made == null) {
                made = new Gamepads(app);
                Activity activity = Services.activity();
                if (activity != null) {
                    made.onActivityResumed(activity);
                }
            }
            for (int id : made.devices.getInputDeviceIds()) {
                made.onInputDeviceAdded(id);
            }
            looked();
        });
    }

    /** Shakes one for so many ms, with a force from 1 to 255. */
    @SuppressWarnings("deprecation") // What is newer needs Android 12.
    static void shake(int id, long time, int force) {
        InputDevice device = InputDevice.getDevice(id);
        if (device == null) {
            return;
        }
        Vibrator vibrator = device.getVibrator();
        if (time <= 0 || force <= 0) {
            vibrator.cancel();
        } else if (Build.VERSION.SDK_INT >= 26) {
            vibrator.vibrate(VibrationEffect.createOneShot(time, force));
        } else {
            vibrator.vibrate(time);
        }
    }

    /** One is there. */
    private static native void came(int id, int maker, String name, boolean canShake, boolean hasTriggers);

    private static native void gone(int id);

    /** Everything that is there has been told. */
    private static native void looked();

    /** Whether the program takes it. */
    private static native boolean key(int id, int code, boolean isDown);

    private static native boolean moved(
            int id, float x, float y, float rightX, float rightY, float left, float right, float across, float along);

    @Override
    @SuppressWarnings("deprecation")
    public void onInputDeviceAdded(int id) {
        InputDevice device = InputDevice.getDevice(id);
        // Some sensors for fingers say that they are gamepads, but have no buttons.
        if (device == null
                || device.isVirtual()
                || (device.getSources() & InputDevice.SOURCE_GAMEPAD) != InputDevice.SOURCE_GAMEPAD
                || !device.hasKeys(KeyEvent.KEYCODE_BUTTON_A)[0]
                || !known.add(id)) {
            return;
        }
        boolean hasTriggers = device.getMotionRange(MotionEvent.AXIS_LTRIGGER) != null
                || device.getMotionRange(MotionEvent.AXIS_BRAKE) != null;
        came(id, device.getVendorId(), device.getName(), device.getVibrator().hasVibrator(), hasTriggers);
    }

    @Override
    public void onInputDeviceRemoved(int id) {
        if (known.remove(id)) {
            gone(id);
        }
    }

    @Override
    public void onInputDeviceChanged(int id) {
        // Its buttons may be known only now.
        onInputDeviceAdded(id);
    }

    private boolean hears(KeyEvent e) {
        int action = e.getAction();
        return known.contains(e.getDeviceId())
                && (action == KeyEvent.ACTION_DOWN || action == KeyEvent.ACTION_UP)
                && key(e.getDeviceId(), e.getKeyCode(), action == KeyEvent.ACTION_DOWN);
    }

    private boolean hears(MotionEvent e) {
        return known.contains(e.getDeviceId())
                && e.isFromSource(InputDevice.SOURCE_JOYSTICK)
                && e.getAction() == MotionEvent.ACTION_MOVE
                && moved(
                        e.getDeviceId(),
                        e.getAxisValue(MotionEvent.AXIS_X),
                        e.getAxisValue(MotionEvent.AXIS_Y),
                        e.getAxisValue(MotionEvent.AXIS_Z),
                        e.getAxisValue(MotionEvent.AXIS_RZ),
                        // They have one of the two names.
                        Math.max(e.getAxisValue(MotionEvent.AXIS_LTRIGGER), e.getAxisValue(MotionEvent.AXIS_BRAKE)),
                        Math.max(e.getAxisValue(MotionEvent.AXIS_RTRIGGER), e.getAxisValue(MotionEvent.AXIS_GAS)),
                        e.getAxisValue(MotionEvent.AXIS_HAT_X),
                        e.getAxisValue(MotionEvent.AXIS_HAT_Y));
    }

    /** What a window calls, with this before it. */
    private final class Before implements InvocationHandler {
        private final Window.Callback after;

        Before(Window.Callback after) {
            this.after = after;
        }

        @Override
        public Object invoke(Object self, Method method, Object[] values) throws Throwable {
            String name = method.getName();
            if (name.equals("dispatchKeyEvent") && hears((KeyEvent) values[0])
                    || name.equals("dispatchGenericMotionEvent") && hears((MotionEvent) values[0])) {
                return true;
            }
            try {
                return method.invoke(after, values);
            } catch (InvocationTargetException e) {
                throw e.getCause();
            }
        }
    }

    @Override
    public void onActivityResumed(Activity activity) {
        Window window = activity.getWindow();
        Window.Callback now = window.getCallback();
        if (now != null && !(Proxy.isProxyClass(now.getClass()) && Proxy.getInvocationHandler(now) instanceof Before)) {
            Class<?>[] kinds = {Window.Callback.class};
            ClassLoader loader = Gamepads.class.getClassLoader();
            window.setCallback((Window.Callback) Proxy.newProxyInstance(loader, kinds, new Before(now)));
        }
    }

    @Override
    public void onActivityCreated(Activity activity, Bundle state) {}

    @Override
    public void onActivityStarted(Activity activity) {}

    @Override
    public void onActivityPaused(Activity activity) {}

    @Override
    public void onActivityStopped(Activity activity) {}

    @Override
    public void onActivitySaveInstanceState(Activity activity, Bundle state) {}

    @Override
    public void onActivityDestroyed(Activity activity) {}
}

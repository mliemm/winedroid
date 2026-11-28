package fx;

public class Native {
    public static native int registeredAdd(int left, int right);

    public static native long callStaticLong(long value);

    public static native void callStaticVoid(int value);

    public static native int unbound(String name, int[] values);

    public static native byte[] xorBytes(byte[] input, int key);

    public static native void overflowRegion(byte[] output);

    public static native void incrementInPlace(byte[] data);

    public static native int stringLength(String text);

    public static native void pinBytes(byte[] data);

    public static native void bumpPinnedAndRelease(byte[] data);

    public static native int startAttached(String name);

    public static native int joinAttached(String name);

    public static native int attachInsideNative();

    public static native int detachInsideNative();

    public static native String selfProbe();

    public static synchronized native int heldProbe();

    public static int recorded;

    public static String threadName;

    public static Thread thread;

    public int counter;

    public static Object lock;

    public static String probe;

    public static void contend(int value) {
        synchronized (lock) {
            recorded = value;
        }
    }

    public static void await() throws InterruptedException {
        synchronized (lock) {
            lock.wait();
        }
    }

    public static void awaitFor(long millis) throws InterruptedException {
        synchronized (lock) {
            lock.wait(millis);
        }
    }

    public static void callSelf() {
        probe = selfProbe();
    }

    public static void recordCurrentThread() {
        thread = Thread.currentThread();
        threadName = thread.getName();
    }

    public static void record(int value) {
        recorded = value;
    }

    public static long scale(long value, int factor) {
        return value * factor + 1;
    }
}

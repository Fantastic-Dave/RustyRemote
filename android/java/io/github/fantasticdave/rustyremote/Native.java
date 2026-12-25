package io.github.fantasticdave.rustyremote;

/** The doorway to the Rust app. */
final class Native {
    static { System.loadLibrary("rustyremote"); }
    static native void init(String files, String cache, int zone, int sdk);
    /** A link, or the path of a .torrent copied into the app's own space. */
    static native void arrived(String what);
    /** An update wasn't installed. The text is empty when the person said no. */
    static native void installFailed(String why);
    static native void picked(String[] paths);
}

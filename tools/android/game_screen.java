    // Called from Rust (platform::set_game_screen). While a game runs the screen stays on and the system bars hide
    // (a swipe from the edge shows them for a moment) and the view is no longer padded by the display cutout; outside a game
    // all of that is as the system has it.
    static volatile boolean readyboyGameOn;

    public void readyboyGame(final boolean on) {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                readyboyGameOn = on;
                getWindow().getDecorView().requestApplyInsets(); // the padding follows the flag
                if (on) {
                    getWindow().addFlags(LayoutParams.FLAG_KEEP_SCREEN_ON);
                } else {
                    getWindow().clearFlags(LayoutParams.FLAG_KEEP_SCREEN_ON);
                }
                if (Build.VERSION.SDK_INT >= 30) {
                    android.view.WindowInsetsController c = getWindow().getInsetsController();
                    if (c != null) {
                        if (on) {
                            c.setSystemBarsBehavior(android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                            c.hide(android.view.WindowInsets.Type.systemBars());
                        } else {
                            c.show(android.view.WindowInsets.Type.systemBars());
                        }
                    }
                } else {
                    int ui = View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
                    getWindow().getDecorView().setSystemUiVisibility(on ? ui : 0);
                }
            }
        });
    }

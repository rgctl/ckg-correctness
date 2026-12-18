package app;

import java.util.ServiceLoader;

public class Main {
    public static void run() {
        for (Spi spi : ServiceLoader.load(Spi.class)) {
            spi.go();
        }
    }

    public static void main(String[] args) {
        run();
    }
}

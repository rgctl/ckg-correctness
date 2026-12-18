package app;

import java.util.ServiceLoader;

public class Main {
    public static void run() {
        for (Spi s : ServiceLoader.load(Spi.class)) {
            s.go();
        }
    }
    public static void main(String[] args) { run(); }
}

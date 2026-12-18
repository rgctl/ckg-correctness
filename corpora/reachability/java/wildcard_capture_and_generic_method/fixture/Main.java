package fixture;

import java.util.Collections;
import java.util.List;

interface Handler {
    void handle();
}

class RealHandler implements Handler {
    @Override
    public void handle() {
        System.out.println("RealHandler.handle");
    }
}

class DecoyHandler {
    public void handle() {
        System.out.println("DecoyHandler.handle");
    }
}

public class Main {
    static <T extends Handler> T pass(T h) {
        return h;
    }

    static void consume(List<? extends Handler> items) {
        for (Handler h : items) {
            pass(h).handle();
        }
    }

    public static void main(String[] args) {
        consume(Collections.singletonList(new RealHandler()));
    }
}

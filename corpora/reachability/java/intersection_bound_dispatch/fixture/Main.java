package fixture;

interface Readable {
    void read();
}

interface Closable {
    void close();
}

class Pipe implements Readable, Closable {
    @Override
    public void read() {
        System.out.println("Pipe.read");
    }

    @Override
    public void close() {
        System.out.println("Pipe.close");
    }
}

class Decoy {
    public void read() {
        System.out.println("Decoy.read");
    }

    public void close() {
        System.out.println("Decoy.close");
    }
}

public class Main {
    static <T extends Readable & Closable> void run(T x) {
        x.read();
        x.close();
    }

    public static void main(String[] args) {
        run(new Pipe());
    }
}

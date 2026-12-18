package fixture;

public class Main {
    public static void worker() { System.out.println("Main.worker"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void launch() throws InterruptedException {
        Thread vt = Thread.startVirtualThread(Main::worker);
        vt.join();
    }
    public static void main(String[] args) throws InterruptedException { launch(); }
}

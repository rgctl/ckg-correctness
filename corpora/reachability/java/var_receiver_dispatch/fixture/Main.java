package fixture;

class Worker { public void run() { System.out.println("Worker.run"); } }
class Decoy { public void run() { System.out.println("Decoy.run"); } }

public class Main {
    public static void invoke() {
        var w = new Worker();
        w.run();
    }
    public static void main(String[] args) { invoke(); }
}

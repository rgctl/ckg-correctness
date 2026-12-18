package fixture;

interface Task { void run(); }
class LocalTask implements Task { public void run() { System.out.println("LocalTask.run"); } }

public class Main {
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void invoke(Task t) { t.run(); }
    public static void main(String[] args) { invoke(Factory.create()); }
}

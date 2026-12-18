package fixture;

class Resource implements AutoCloseable {
    public void close() { System.out.println("Resource.close"); }
}

public class Main {
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void use() {
        try (Resource r = new Resource()) {
            System.out.println("Main.use");
        }
    }
    public static void main(String[] args) { use(); }
}

package fixture;

public class Supplier {
    public static Runnable supply() { return Main::returnedTarget; }
}

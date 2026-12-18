package api;

public class Base {
    void hidden() { System.out.println("api.Base.hidden"); }
    public static void invoke(Base b) { b.hidden(); }
}

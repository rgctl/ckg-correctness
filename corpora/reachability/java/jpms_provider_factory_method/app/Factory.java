package app;

public class Factory {
    public static Spi provider() {
        System.out.println("app.Factory.provider");
        return new Impl();
    }
}

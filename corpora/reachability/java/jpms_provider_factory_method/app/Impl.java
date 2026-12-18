package app;

public class Impl implements Spi {
    @Override
    public void go() {
        System.out.println("app.Impl.go");
    }
}

package app;

public class Decoy implements Spi {
    @Override
    public void go() {
        System.out.println("app.Decoy.go");
    }
}

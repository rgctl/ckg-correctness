package api;

public class Base {
    protected void act() {
        System.out.println("api.Base.act");
    }

    public void invoke() {
        act();
    }
}

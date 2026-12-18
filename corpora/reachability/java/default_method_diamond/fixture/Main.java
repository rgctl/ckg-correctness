package fixture;

interface Top { default void run() { System.out.println("Top.run"); } }
interface Left extends Top {}
interface Right extends Top { default void run() { System.out.println("Right.run"); } }
class DefaultImpl implements Left, Right {}
class CustomImpl implements Left, Right { public void run() { System.out.println("CustomImpl.run"); } }
class Decoy { public void run() { System.out.println("Decoy.run"); } }

public class Main {
    public static void invoke(Top t) { t.run(); }
    public static void main(String[] args) {
        invoke(new DefaultImpl());
        invoke(new CustomImpl());
    }
}

package fixture;

sealed interface Shape permits Circle, Square { void draw(); }
final class Circle implements Shape { public void draw() { System.out.println("Circle.draw"); } }
final class Square implements Shape { public void draw() { System.out.println("Square.draw"); } }
final class Decoy { public void draw() { System.out.println("Decoy.draw"); } }

public class Main {
    public static void invoke(Shape s) { s.draw(); }
    public static void main(String[] args) {
        invoke(new Circle());
        invoke(new Square());
    }
}

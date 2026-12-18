package fixture;

record Point(int x, int y) {
    Point {
        System.out.println("Point.<init>");
    }
    String label() {
        System.out.println("Point.label");
        return x + "," + y;
    }
    void decoy() { System.out.println("Point.decoy"); }
}

public class Main {
    public static Point create() { return new Point(1, 2); }
    public static String read(Point p) { return p.label(); }
    public static void main(String[] args) { read(create()); }
}

package fixture;

interface Store { void save(); }
class MemoryStore implements Store { public void save() { System.out.println("MemoryStore.save"); } }
class SqlStore implements Store { public void save() { System.out.println("SqlStore.save"); } }
class UnusedStore implements Store { public void save() { System.out.println("UnusedStore.save"); } }
class WrongStore { public void save(int extra) { System.out.println("WrongStore.save"); } }

public class Main {
    public static void invoke(Store s) { s.save(); }
    public static void main(String[] args) {
        invoke(new MemoryStore());
        invoke(new SqlStore());
    }
}

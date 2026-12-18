package fixture;

interface Labeled {
    String label();
}

record User(String label) implements Labeled {}

class Decoy {
    String label() {
        return "decoy";
    }
}

public class Main {
    static String invoke(Labeled l) {
        String s = l.label();
        System.out.println(s);
        return s;
    }

    public static void main(String[] args) {
        invoke(new User("User.label"));
    }
}

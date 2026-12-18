package fixture;

class Animal {}

class Dog extends Animal {}

class Base {
    Animal produce() {
        System.out.println("Base.produce");
        return new Animal();
    }
}

class Sub extends Base {
    @Override
    Dog produce() {
        System.out.println("Sub.produce");
        return new Dog();
    }
}

class Decoy {
    Dog produce() {
        System.out.println("Decoy.produce");
        return new Dog();
    }
}

public class Main {
    static Animal invoke(Base b) {
        return b.produce();
    }

    public static void main(String[] args) {
        invoke(new Base());
        invoke(new Sub());
    }
}

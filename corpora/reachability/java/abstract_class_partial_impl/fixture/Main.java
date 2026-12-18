package fixture;

interface Job {
    void step1();
    void step2();
}

abstract class BaseJob implements Job {
    @Override
    public void step1() {
        System.out.println("BaseJob.step1");
    }
}

class ConcreteJob extends BaseJob {
    @Override
    public void step2() {
        System.out.println("ConcreteJob.step2");
    }
}

class DecoyJob {
    public void step1() {
        System.out.println("DecoyJob.step1");
    }

    public void step2() {
        System.out.println("DecoyJob.step2");
    }
}

public class Main {
    static void run(Job j) {
        j.step1();
        j.step2();
    }

    public static void main(String[] args) {
        run(new ConcreteJob());
    }
}

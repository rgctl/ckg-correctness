package ext;

import api.Base;

public class Sub extends Base {
    @Override
    protected void act() {
        System.out.println("ext.Sub.act");
    }
}

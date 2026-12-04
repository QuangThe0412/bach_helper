package jp.co.vinculumjapan.mdware.gaibuif.util;

import java.util.ArrayList;
import java.util.List;

import jp.co.vinculumjapan.swc.commons.dao.BatchController;

public class TestChainBatch {

    public static void main(String[] args) {
        List batchList = getBatchList();
        BatchController bc;
        
        for (int i = 0; i < batchList.size(); i++) {
            String batch = (String) batchList.get(i);
            bc = new BatchController(new String[] { batch });
            bc.executeBatch("jp.co.vinculumjapan.swc.commons.dao.BatchDaoInvoker");
        }
    }
    
    private static List getBatchList() {
        
        List<String> list = new ArrayList<String>();
        list.add("GIBBXXXXX"); 
        
        return list;
        
    }
}
